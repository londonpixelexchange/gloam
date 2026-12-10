use anyhow::{bail, Context, Result};
use libloading::Library;
use std::{
    collections::VecDeque,
    ffi::{c_double, c_int, c_ulong, c_void},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::config::expand_home;

pub const RATE: usize = 44100;
pub const CHUNK: usize = 1024;
pub const FFT: usize = 2048;
type Block = Vec<[i16; 2]>;
const SILENCE: [[i16; 2]; CHUNK] = [[0, 0]; CHUNK];

pub fn is_url(source: &str) -> bool {
    source.split_once("://").is_some_and(|(scheme, _)| {
        ["http", "https", "icy"]
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s))
    })
}

fn playlist_path(source: &str) -> bool {
    source
        .split(['?', '#'])
        .next()
        .unwrap_or(source)
        .to_ascii_lowercase()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "m3u" | "m3u8" | "pls"))
}

fn playlist(text: &str, base: &str) -> Option<Vec<String>> {
    if text.contains("#EXT-X-") {
        return None;
    }
    Some(
        text.lines()
            .filter_map(|line| {
                let mut line = line.trim().trim_start_matches('\u{feff}');
                if line.is_empty() || line.starts_with(['#', '[']) {
                    return None;
                }
                if let Some((key, value)) = line.split_once('=') {
                    let key = key.trim().to_ascii_lowercase();
                    if key
                        .strip_prefix("file")
                        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    {
                        line = value.trim();
                    } else if !is_url(line) {
                        return None;
                    }
                }
                if line.is_empty() {
                    return None;
                }
                Some(if is_url(line) {
                    line.to_owned()
                } else if is_url(base) {
                    relative_url(base, line)
                } else {
                    Path::new(base)
                        .parent()
                        .unwrap_or_else(|| Path::new("."))
                        .join(expand_home(line))
                        .to_string_lossy()
                        .into_owned()
                })
            })
            .collect(),
    )
}

fn relative_url(base: &str, path: &str) -> String {
    let (scheme, rest) = base.split_once("://").unwrap();
    if path.starts_with("//") {
        return format!("{scheme}:{path}");
    }
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (authority, base_path) = rest.split_once('/').unwrap_or((rest, ""));
    if path.starts_with('?') || path.starts_with('#') {
        return format!("{scheme}://{rest}{path}");
    }
    let directory = base_path.rsplit_once('/').map_or("", |(parent, _)| parent);
    let joined = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{directory}/{path}")
    };
    let (raw_path, suffix) = joined
        .find(['?', '#'])
        .map_or((joined.as_str(), ""), |i| joined.split_at(i));
    let mut segments = Vec::new();
    for part in raw_path.trim_start_matches('/').split('/') {
        match part {
            "." => {}
            ".." => {
                segments.pop();
            }
            _ => segments.push(part),
        }
    }
    format!("{scheme}://{authority}/{}{suffix}", segments.join("/"))
}

pub fn expand_sources(sources: &[String]) -> Result<Vec<String>> {
    let mut expanded = Vec::new();
    for source in sources {
        if !is_url(source) && playlist_path(source) && Path::new(source).is_file() {
            let text = fs::read(source).with_context(|| format!("reading playlist {source:?}"))?;
            if let Some(entries) = playlist(&String::from_utf8_lossy(&text), source) {
                expanded.extend(entries);
                continue;
            }
        }
        expanded.push(source.clone());
    }
    Ok(expanded)
}

pub fn short_name(source: &str) -> &str {
    if let Some((_, name)) = source.split_once("://").filter(|_| is_url(source)) {
        return name
            .split(['?', '#'])
            .next()
            .unwrap_or(name)
            .trim_end_matches('/');
    }
    source.rsplit('/').next().unwrap_or(source)
}

fn prepare_url(source: &str, shared: &Shared) -> Result<String> {
    let mut source = if source
        .get(..6)
        .is_some_and(|s| s.eq_ignore_ascii_case("icy://"))
    {
        format!("http://{}", &source[6..])
    } else {
        source.to_owned()
    };
    for _ in 0..4 {
        if !is_url(&source) || !playlist_path(&source) || shared.cancel.load(Relaxed) {
            return Ok(source);
        }
        // FFmpeg reads HLS itself. A bounded GET also handles ordinary PLS/M3U links.
        let ua = concat!("gloam/", env!("CARGO_PKG_VERSION"));
        let Ok(mut child) = Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--location",
                "--max-time",
                "10",
                "--max-filesize",
                "65536",
                "--proto",
                "=http,https",
                "--proto-redir",
                "=http,https",
                "--user-agent",
                ua,
                "--write-out",
                "\n%{url_effective}",
                "--url",
                &source,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return Ok(source);
        };
        let stdout = child.stdout.take().unwrap();
        shared.set_child(child);
        let mut bytes = Vec::new();
        let read = stdout.take(66000).read_to_end(&mut bytes);
        let interrupted = read.is_err() || bytes.len() == 66000 || shared.cancel.load(Relaxed);
        if interrupted {
            shared.kill_child();
        }
        let success = shared.wait_child().is_some_and(|s| s.success());
        if interrupted || !success {
            return Ok(source);
        }
        let text = String::from_utf8_lossy(&bytes);
        let Some((content, effective)) = text.rsplit_once('\n') else {
            return Ok(source);
        };
        match playlist(content, effective) {
            None => return Ok(source),
            Some(entries) => {
                source = entries
                    .into_iter()
                    .next()
                    .context("the playlist is empty")?;
                if source
                    .get(..6)
                    .is_some_and(|s| s.eq_ignore_ascii_case("icy://"))
                {
                    source.replace_range(..6, "http://");
                }
            }
        }
    }
    if !playlist_path(&source) {
        return Ok(source);
    }
    bail!("playlists nested too deep")
}

pub struct Playback {
    pub volume: f64,
    pub muted: bool,
    pub ahead: f64,
    sound: bool,
    latency: Option<f64>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

struct Shared {
    track: Mutex<Track>,
    child: Mutex<Option<Child>>,
    cancel: AtomicBool,
    gain: AtomicU64,
    ahead: AtomicU64,
}

struct Track {
    samples: [f64; FFT],
    fed: Instant,
    played: bool,
    finished: bool,
    state: String,
    name: String,
    title: String,
    artist: String,
    stream_title: String,
    error: String,
    output: String,
    peak: f64,
    latency: f64,
    buffered: f64,
    gaps: usize,
}

impl Shared {
    fn new(gain: f64, ahead: f64) -> Self {
        Self {
            child: Mutex::new(None),
            cancel: AtomicBool::new(false),
            gain: AtomicU64::new(gain.to_bits()),
            ahead: AtomicU64::new(ahead.to_bits()),
            track: Mutex::new(Track {
                samples: [0.0; FFT],
                fed: Instant::now(),
                played: false,
                finished: false,
                state: "connecting".into(),
                name: String::new(),
                title: String::new(),
                artist: String::new(),
                stream_title: String::new(),
                error: String::new(),
                output: String::new(),
                peak: 0.0,
                latency: 0.0,
                buffered: 0.0,
                gaps: 0,
            }),
        }
    }

    fn set_child(&self, mut child: Child) {
        let mut slot = self.child.lock().unwrap();
        if self.cancel.load(Relaxed) {
            let _ = child.kill();
        }
        *slot = Some(child);
    }

    fn kill_child(&self) {
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }

    fn wait_child(&self) -> Option<std::process::ExitStatus> {
        loop {
            let result = self.child.lock().unwrap().as_mut()?.try_wait();
            match result {
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Ok(Some(status)) => {
                    self.child.lock().unwrap().take();
                    return Some(status);
                }
                Err(_) => return None,
            }
        }
    }

    fn heard(&self, block: &[[i16; 2]]) {
        let mut track = self.track.lock().unwrap();
        track.samples.copy_within(CHUNK.., 0);
        for (sample, [left, right]) in track.samples[FFT - CHUNK..].iter_mut().zip(block) {
            *sample = (f64::from(*left) + f64::from(*right)) / 65536.0;
        }
        track.fed = Instant::now();
    }
}

impl Playback {
    pub fn new(sound: bool, latency: Option<f64>, volume: f64, ahead: f64) -> Self {
        Self {
            volume,
            muted: false,
            ahead,
            sound,
            latency,
            shared: Arc::new(Shared::new(volume, ahead)),
            worker: None,
        }
    }

    pub fn play(&mut self, source: String) {
        self.stop();
        self.shared = Arc::new(Shared::new(self.gain(), self.ahead));
        let shared = Arc::clone(&self.shared);
        let (sound, latency) = (self.sound, self.latency);
        self.worker = Some(thread::spawn(move || {
            let result = play_track(&source, &shared, sound, latency);
            let mut track = shared.track.lock().unwrap();
            track.state = match result {
                Err(error) => format!("couldn't play: {error}"),
                Ok(()) if !track.played && !track.error.is_empty() => {
                    format!("couldn't play: {}", track.error)
                }
                Ok(()) if !track.played => "couldn't play: no audio decoded".into(),
                Ok(()) => "ended".into(),
            };
            track.finished = true;
        }));
    }

    fn stop(&mut self) {
        self.shared.cancel.store(true, Relaxed);
        self.shared.kill_child();
        if let Some(worker) = self.worker.take() {
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }

    fn gain(&self) -> f64 {
        if self.muted {
            0.0
        } else {
            self.volume
        }
    }

    pub fn set_controls(&self) {
        self.shared.gain.store(self.gain().to_bits(), Relaxed);
        self.shared.ahead.store(self.ahead.to_bits(), Relaxed);
    }

    pub fn samples(&self) -> [f64; FFT] {
        let track = self.shared.track.lock().unwrap();
        if track.fed.elapsed().as_secs_f64() > 0.3 {
            [0.0; FFT]
        } else {
            track.samples
        }
    }

    pub fn status(&self) -> (bool, bool, String, String) {
        let t = self.shared.track.lock().unwrap();
        let title = if !t.stream_title.is_empty() {
            t.stream_title.clone()
        } else {
            [t.artist.as_str(), t.title.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" - ")
        };
        let display = [t.name.as_str(), title.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(": ");
        (t.finished, t.played, t.state.clone(), display)
    }

    pub fn info(&self) -> String {
        let t = self.shared.track.lock().unwrap();
        if !self.sound {
            return format!("sound: none (--no-sound) [{}]", t.state);
        }
        format!("sound: {}, speakers {:.0}ms, picture ahead {:.0}ms, level {:.0}%, buffered {:.1}s, gaps {}{} [{}]",
            t.output, t.latency * 1000.0, self.ahead * 1000.0, t.peak * 100.0, t.buffered, t.gaps,
            if self.muted { ", MUTED" } else { "" }, t.state)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop();
    }
}

fn play_track(source: &str, shared: &Arc<Shared>, sound: bool, latency: Option<f64>) -> Result<()> {
    let source = prepare_url(source, shared)?;
    if shared.cancel.load(Relaxed) {
        return Ok(());
    }
    let mut command = Command::new("ffmpeg");
    command.args([
        "-nostdin",
        "-hide_banner",
        "-nostats",
        "-loglevel",
        "verbose",
    ]);
    if is_url(&source) {
        command.args([
            "-user_agent",
            concat!("gloam/", env!("CARGO_PKG_VERSION")),
            "-icy",
            "1",
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_delay_max",
            "5",
            "-rw_timeout",
            "15000000",
        ]);
    }
    let mut child = command
        .arg("-i")
        .arg(&source)
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-c:a",
            "pcm_s16le",
            "-f",
            "s16le",
            "-ac",
            "2",
            "-ar",
            "44100",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("starting ffmpeg (install it with Homebrew or your package manager)")?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    shared.set_child(child);
    let metadata = Arc::clone(shared);
    let log = thread::spawn(move || {
        for line in BufReader::new(stderr).split(b'\n').map_while(Result::ok) {
            read_metadata(&metadata, &line);
        }
    });
    let (send, blocks) = mpsc::sync_channel(128);
    let reader = thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        loop {
            let mut bytes = [0u8; CHUNK * 4];
            let mut read = 0;
            while read < bytes.len() {
                match stdout.read(&mut bytes[read..]) {
                    Ok(0) => break,
                    Ok(n) => read += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if read == 0
                || send
                    .send(
                        bytes
                            .chunks_exact(4)
                            .map(|b| {
                                [
                                    i16::from_le_bytes([b[0], b[1]]),
                                    i16::from_le_bytes([b[2], b[3]]),
                                ]
                            })
                            .collect(),
                    )
                    .is_err()
            {
                break;
            }
        }
    });
    let result = consume(shared, blocks, sound, latency);
    if result.is_err() || shared.cancel.load(Relaxed) {
        shared.kill_child();
    }
    shared.wait_child();
    let _ = reader.join();
    let _ = log.join();
    result
}

fn read_metadata(shared: &Shared, line: &[u8]) {
    let latin1;
    let line = match std::str::from_utf8(line) {
        Ok(line) => line,
        Err(_) => {
            latin1 = line.iter().map(|&b| char::from(b)).collect::<String>();
            &latin1
        }
    }
    .trim();
    if line.is_empty() {
        return;
    }
    let mut t = shared.track.lock().unwrap();
    let entry = line
        .split_once("Metadata update for ")
        .map_or(line, |(_, rest)| rest);
    if let Some((key, value)) = entry.split_once(':') {
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "streamtitle" => t.stream_title = value.to_owned(),
            "icy-name" if t.name.is_empty() => t.name = value.to_owned(),
            "title" if t.title.is_empty() => t.title = value.to_owned(),
            "artist" if t.artist.is_empty() => t.artist = value.to_owned(),
            _ => {}
        }
    }
    if !t.played && !line.contains("Exiting with exit code") {
        t.error = line.to_owned();
    }
}

fn consume(
    shared: &Shared,
    blocks: Receiver<Block>,
    sound: bool,
    latency: Option<f64>,
) -> Result<()> {
    let mut sink = if sound {
        Some(Output::open(shared)?)
    } else {
        None
    };
    let latency = sink
        .as_ref()
        .map_or(0.0, |s| latency.unwrap_or_else(|| s.latency()));
    {
        let mut t = shared.track.lock().unwrap();
        t.output = sink.as_ref().map_or("none", Output::name).to_owned();
        t.latency = latency;
    }
    let tick = Duration::from_secs_f64(CHUNK as f64 / RATE as f64);
    let mut next = Instant::now();
    let mut audio_delay = VecDeque::new();
    let mut visual_delay = VecDeque::new();
    let mut prebuffer = VecDeque::new();
    let mut disconnected = false;
    let mut startup = true;
    while !shared.cancel.load(Relaxed) {
        if startup {
            let mut t = shared.track.lock().unwrap();
            t.buffered = prebuffer.len() as f64 * tick.as_secs_f64();
            drop(t);
            while !disconnected && prebuffer.len() < if sound { 21 } else { 1 } {
                if shared.cancel.load(Relaxed) {
                    return Ok(());
                }
                match blocks.recv_timeout(Duration::from_millis(25)) {
                    Ok(block) => prebuffer.push_back(block),
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => disconnected = true,
                }
            }
            startup = false;
        }
        let block = if let Some(block) = prebuffer.pop_front() {
            Some(block)
        } else if !disconnected {
            match blocks.recv_timeout(tick) {
                Ok(block) => Some(block),
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    None
                }
                Err(RecvTimeoutError::Timeout) => {
                    let mut t = shared.track.lock().unwrap();
                    t.gaps += 1;
                    t.state = "buffering".into();
                    startup = true;
                    continue;
                }
            }
        } else {
            None
        };
        if block.is_none() && audio_delay.is_empty() && visual_delay.is_empty() {
            break;
        }
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now);
        }
        next = next.max(now) + tick;
        if shared.cancel.load(Relaxed) {
            break;
        }
        let offset = if sound {
            ((latency - f64::from_bits(shared.ahead.load(Relaxed))) / tick.as_secs_f64()).round()
                as isize
        } else {
            0
        };
        let hold = (-offset).clamp(0, 100) as usize;
        let delay = offset.clamp(0, 100) as usize;
        let playing = block.is_some();
        if let Some(block) = block {
            if sound {
                audio_delay.push_back(block.clone());
            }
            visual_delay.push_back(block);
        }
        while visual_delay.len() > delay || (!playing && !visual_delay.is_empty()) {
            shared.heard(&visual_delay.pop_front().unwrap());
            if !playing {
                break;
            }
        }
        while audio_delay.len() > hold + 1 {
            audio_delay.pop_front();
        }
        let mut peak: f64 = 0.0;
        if let Some(sink) = &mut sink {
            let mut block = if audio_delay.len() > hold || !playing {
                audio_delay.pop_front()
            } else {
                None
            }
            .unwrap_or_else(|| SILENCE.to_vec());
            let gain = f64::from_bits(shared.gain.load(Relaxed));
            for stereo in &mut block {
                for sample in stereo {
                    *sample = (f64::from(*sample) * gain).clamp(-32768.0, 32767.0) as i16;
                    peak = peak.max(f64::from(*sample).abs() / 32768.0);
                }
            }
            sink.write(&block)?;
        }
        let mut t = shared.track.lock().unwrap();
        t.played |= playing;
        t.state = "playing".into();
        t.peak = peak.max(t.peak * 0.9);
        t.buffered = prebuffer.len() as f64 * tick.as_secs_f64();
    }
    if let Some(sink) = &mut sink {
        if !shared.cancel.load(Relaxed) {
            sink.drain(shared, latency);
        }
    }
    Ok(())
}

enum Output {
    PortAudio(PortAudio),
    Pipe {
        name: &'static str,
        child: Child,
        stdin: Option<ChildStdin>,
    },
}

impl Output {
    fn open(shared: &Shared) -> Result<Self> {
        if let Ok(audio) = PortAudio::open(shared) {
            return Ok(Self::PortAudio(audio));
        }
        let commands: &[(&str, &[&str])] = &[
            (
                "ffplay",
                &[
                    "-nodisp",
                    "-autoexit",
                    "-loglevel",
                    "error",
                    "-f",
                    "s16le",
                    "-ar",
                    "44100",
                    "-ch_layout",
                    "stereo",
                    "-i",
                    "pipe:0",
                ],
            ),
            (
                "paplay",
                &["--raw", "--format=s16le", "--rate=44100", "--channels=2"],
            ),
            (
                "pw-cat",
                &[
                    "--playback",
                    "--format=s16",
                    "--rate=44100",
                    "--channels=2",
                    "-",
                ],
            ),
            (
                "aplay",
                &["-q", "-t", "raw", "-f", "S16_LE", "-r", "44100", "-c", "2"],
            ),
            (
                "play",
                &[
                    "-q", "-t", "raw", "-r", "44100", "-e", "signed", "-b", "16", "-c", "2", "-",
                ],
            ),
        ];
        let core_audio = [(
            "ffmpeg",
            &[
                "-loglevel",
                "quiet",
                "-f",
                "s16le",
                "-ar",
                "44100",
                "-ch_layout",
                "stereo",
                "-i",
                "pipe:0",
                "-f",
                "audiotoolbox",
                "-",
            ][..],
        )];
        let mac_fallback = if cfg!(target_os = "macos") {
            &core_audio[..]
        } else {
            &[]
        };
        for &(name, args) in commands.iter().chain(mac_fallback) {
            if shared.cancel.load(Relaxed) {
                bail!("playback cancelled");
            }
            if let Ok(mut child) = Command::new(name)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                thread::sleep(Duration::from_millis(100));
                if child.try_wait()?.is_none() {
                    let stdin = child.stdin.take();
                    let name = if name == "ffmpeg" {
                        "ffmpeg (Core Audio)"
                    } else {
                        name
                    };
                    return Ok(Self::Pipe { name, child, stdin });
                }
            }
        }
        bail!("no audio output available; install PortAudio or ffplay, or use --no-sound")
    }

    fn name(&self) -> &str {
        match self {
            Self::PortAudio(_) => "PortAudio",
            Self::Pipe { name, .. } => name,
        }
    }

    fn latency(&self) -> f64 {
        match self {
            Self::PortAudio(p) => p.latency,
            Self::Pipe { .. } => 0.15,
        }
    }

    fn write(&mut self, block: &[[i16; 2]]) -> Result<()> {
        match self {
            Self::PortAudio(p) => p.write(block),
            Self::Pipe { stdin, .. } => {
                let mut bytes = [0; CHUNK * 4];
                for ([l, r], chunk) in block.iter().zip(bytes.chunks_exact_mut(4)) {
                    chunk[..2].copy_from_slice(&l.to_le_bytes());
                    chunk[2..].copy_from_slice(&r.to_le_bytes());
                }
                stdin
                    .as_mut()
                    .context("audio pipe closed")?
                    .write_all(&bytes)
                    .context("audio player stopped")
            }
        }
    }

    fn drain(&mut self, shared: &Shared, latency: f64) {
        match self {
            Self::PortAudio(_) => {
                let deadline = Instant::now() + Duration::from_secs_f64(latency.clamp(0.0, 2.0));
                while Instant::now() < deadline && !shared.cancel.load(Relaxed) {
                    thread::sleep(Duration::from_millis(10));
                }
            }
            Self::Pipe { stdin, child, .. } => {
                stdin.take();
                let deadline = Instant::now() + Duration::from_secs(2);
                while Instant::now() < deadline
                    && !shared.cancel.load(Relaxed)
                    && matches!(child.try_wait(), Ok(None))
                {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Self::Pipe { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

type PaResult = unsafe extern "C" fn() -> c_int;
type PaStreamResult = unsafe extern "C" fn(*mut c_void) -> c_int;
type PaOpen = unsafe extern "C" fn(
    *mut *mut c_void,
    c_int,
    c_int,
    c_ulong,
    c_double,
    c_ulong,
    *const c_void,
    *mut c_void,
) -> c_int;
type PaWrite = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_int;

#[repr(C)]
struct PaStreamInfo {
    struct_version: c_int,
    input_latency: c_double,
    output_latency: c_double,
    sample_rate: c_double,
}

static PORTAUDIO: Mutex<()> = Mutex::new(());

struct PortAudio {
    _library: Library,
    stream: *mut c_void,
    close: PaStreamResult,
    abort: PaStreamResult,
    terminate: PaResult,
    write: PaWrite,
    latency: f64,
    _guard: MutexGuard<'static, ()>,
}

impl PortAudio {
    fn open(shared: &Shared) -> Result<Self> {
        // The old playback worker can still be closing its PortAudio stream.
        let guard = PORTAUDIO.lock().unwrap();
        if shared.cancel.load(Relaxed) {
            bail!("playback cancelled");
        }
        let candidates: &[&str] = if cfg!(target_os = "macos") {
            &[
                "libportaudio.2.dylib",
                "/opt/homebrew/opt/portaudio/lib/libportaudio.2.dylib",
                "/usr/local/opt/portaudio/lib/libportaudio.2.dylib",
            ]
        } else {
            &["libportaudio.so.2", "libportaudio.so"]
        };
        let mut paths: Vec<PathBuf> = candidates.iter().map(PathBuf::from).collect();
        if let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize()) {
            if let Some(cellar) = exe
                .ancestors()
                .find(|p| p.file_name().is_some_and(|n| n == "Cellar"))
            {
                if let Some(prefix) = cellar.parent() {
                    paths.insert(0, prefix.join("opt/portaudio/lib").join(candidates[0]));
                }
            }
        }
        // The symbols and ABI are defined by PortAudio v19. Keep the library loaded for the stream's lifetime.
        unsafe {
            let library = paths
                .into_iter()
                .find_map(|path| Library::new(path).ok())
                .context("loading PortAudio")?;
            let init = *library.get::<PaResult>(b"Pa_Initialize")?;
            let terminate = *library.get::<PaResult>(b"Pa_Terminate")?;
            let open = *library.get::<PaOpen>(b"Pa_OpenDefaultStream")?;
            let start = *library.get::<PaStreamResult>(b"Pa_StartStream")?;
            let close = *library.get::<PaStreamResult>(b"Pa_CloseStream")?;
            let abort = *library.get::<PaStreamResult>(b"Pa_AbortStream")?;
            let write = *library.get::<PaWrite>(b"Pa_WriteStream")?;
            let info = *library.get::<unsafe extern "C" fn(*mut c_void) -> *const PaStreamInfo>(
                b"Pa_GetStreamInfo",
            )?;
            if init() != 0 {
                bail!("initializing PortAudio");
            }
            let mut stream = std::ptr::null_mut();
            let status = open(
                &mut stream,
                0,
                2,
                0x8,
                RATE as f64,
                CHUNK as c_ulong,
                std::ptr::null(),
                std::ptr::null_mut(),
            );
            if status != 0 {
                terminate();
                bail!("opening default PortAudio output ({status})");
            }
            let status = start(stream);
            if status != 0 {
                close(stream);
                terminate();
                bail!("starting PortAudio ({status})");
            }
            let latency = info(stream).as_ref().map_or(0.0, |i| i.output_latency);
            Ok(Self {
                _library: library,
                stream,
                close,
                abort,
                terminate,
                write,
                latency,
                _guard: guard,
            })
        }
    }

    fn write(&mut self, block: &[[i16; 2]]) -> Result<()> {
        // The block is interleaved, native-endian stereo i16 with one pair per frame.
        let status =
            unsafe { (self.write)(self.stream, block.as_ptr().cast(), block.len() as c_ulong) };
        if !matches!(status, 0 | -9980) {
            bail!("PortAudio output failed ({status})");
        }
        Ok(())
    }
}

impl Drop for PortAudio {
    fn drop(&mut self) {
        // The stream is open and exclusively used by the playback worker.
        unsafe {
            (self.abort)(self.stream);
            (self.close)(self.stream);
            (self.terminate)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_playlist_links_and_leaves_hls_to_ffmpeg() {
        let content = "\u{feff}[playlist]\nNumberOfEntries=2\nFile1=../radio.mp3?token=x\nFile2=//ice.example/live\n";
        assert_eq!(
            playlist(content, "https://example.org/feeds/radio/list.pls").unwrap(),
            [
                "https://example.org/feeds/radio.mp3?token=x",
                "https://ice.example/live",
            ]
        );
        assert!(playlist(
            "#EXTM3U\n#EXT-X-TARGETDURATION:10",
            "https://example.org/live.m3u8"
        )
        .is_none());
    }

    #[test]
    fn parses_icy_metadata_updates() {
        let shared = Shared::new(1.0, 0.13);
        read_metadata(&shared, b"    icy-name        : Test station");
        read_metadata(
            &shared,
            b"[http @ 0x123] Metadata update for StreamTitle: First track",
        );
        read_metadata(
            &shared,
            b"[http @ 0x123] Metadata update for StreamTitle: Second track",
        );
        let track = shared.track.lock().unwrap();
        assert_eq!(track.name, "Test station");
        assert_eq!(track.stream_title, "Second track");
    }
}
