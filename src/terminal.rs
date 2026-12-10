use crate::config::Cli;
use crate::shader::{Grid, Pixel};
use anyhow::{ensure, Result};
use std::{
    fmt::Write as _,
    io::{self, IsTerminal, Write},
    mem::MaybeUninit,
    os::fd::AsRawFd,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use unicode_width::UnicodeWidthChar;

const CSI: &str = "\x1b[";
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn interrupt(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::Relaxed);
}

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

pub struct Terminal {
    fd: libc::c_int,
    saved: libc::termios,
    old_term: libc::sighandler_t,
    old_int: libc::sighandler_t,
    out: io::StdoutLock<'static>,
    sync: bool,
}

impl Terminal {
    pub fn open(sync: bool) -> Result<Self> {
        ensure!(io::stdin().is_terminal(), "gloam needs a terminal");
        let fd = io::stdin().as_raw_fd();
        let mut saved = MaybeUninit::uninit();
        // The descriptor is a terminal and the OS fills the whole termios structure.
        let (saved, old_term, old_int) = unsafe {
            if libc::tcgetattr(fd, saved.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error().into());
            }
            let saved = saved.assume_init();
            let mut mode = saved;
            libc::cfmakeraw(&mut mode);
            if libc::tcsetattr(fd, libc::TCSANOW, &mode) != 0 {
                return Err(io::Error::last_os_error().into());
            }
            (
                saved,
                libc::signal(libc::SIGTERM, interrupt as *const () as libc::sighandler_t),
                libc::signal(libc::SIGINT, interrupt as *const () as libc::sighandler_t),
            )
        };
        let mut terminal = Self {
            fd,
            saved,
            old_term,
            old_int,
            out: io::stdout().lock(),
            sync,
        };
        terminal.out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J")?;
        terminal.out.flush()?;
        Ok(terminal)
    }

    pub fn size(&self) -> (usize, usize) {
        let mut size = MaybeUninit::<libc::winsize>::zeroed();
        // TIOCGWINSZ writes the window dimensions to the zeroed structure.
        unsafe {
            if libc::ioctl(self.fd, libc::TIOCGWINSZ, size.as_mut_ptr()) == 0 {
                let size = size.assume_init();
                if size.ws_col > 0 && size.ws_row > 0 {
                    return (
                        usize::from(size.ws_col).max(4),
                        usize::from(size.ws_row).max(4),
                    );
                }
            }
        }
        (80, 24)
    }

    pub fn read(&self, wait: Duration, keys: &mut Keys) -> io::Result<Vec<Key>> {
        let mut poll = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let timeout = wait.as_millis().clamp(0, i32::MAX as u128) as i32;
        // poll and read use exclusively borrowed stack buffers with the lengths supplied.
        unsafe {
            let ready = libc::poll(&mut poll, 1, timeout);
            if ready == -1 {
                let e = io::Error::last_os_error();
                if e.kind() != io::ErrorKind::Interrupted {
                    return Err(e);
                }
            } else if ready > 0 {
                let mut buffer = [0u8; 4096];
                let n = libc::read(self.fd, buffer.as_mut_ptr().cast(), buffer.len());
                if n > 0 {
                    return Ok(keys.feed(&buffer[..n as usize]));
                }
                if n == 0 {
                    return Ok(vec![Key::Quit]);
                }
                let e = io::Error::last_os_error();
                if e.kind() != io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        }
        Ok(Vec::new())
    }

    pub fn query_background(&mut self) -> io::Result<()> {
        self.out.write_all(b"\x1b]11;?\x07")?;
        self.out.flush()
    }

    pub fn write_frame(&mut self, frame: &str, clear: bool) -> io::Result<()> {
        if frame.is_empty() && !clear {
            return Ok(());
        }
        if self.sync {
            self.out.write_all(b"\x1b[?2026h")?;
        }
        if clear {
            self.out.write_all(b"\x1b[0m\x1b[2J")?;
        }
        self.out.write_all(frame.as_bytes())?;
        if self.sync {
            self.out.write_all(b"\x1b[?2026l")?;
        }
        self.out.flush()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self
            .out
            .write_all(b"\x1b[?2026l\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = self.out.flush();
        // Restore the terminal settings and signal dispositions captured on entry.
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSADRAIN, &self.saved);
            libc::signal(libc::SIGTERM, self.old_term);
            libc::signal(libc::SIGINT, self.old_int);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Cancel,
    Clear,
    Left,
    Right,
    Up,
    Down,
    Quit,
}

#[derive(Default)]
pub struct Keys {
    pending: Vec<u8>,
    pub background: Option<[u8; 3]>,
}

impl Keys {
    fn feed(&mut self, bytes: &[u8]) -> Vec<Key> {
        self.pending.extend_from_slice(bytes);
        let mut keys = Vec::new();
        let mut at = 0;
        while at < self.pending.len() {
            let rest = &self.pending[at..];
            if rest[0] == 27 {
                let Some(&second) = rest.get(1) else { break };
                let (end, key) = match second {
                    b'[' | b'O' => {
                        let Some(end) = rest
                            .iter()
                            .enumerate()
                            .skip(2)
                            .find_map(|(i, b)| (0x40..=0x7e).contains(b).then_some(i))
                        else {
                            break;
                        };
                        let key = match rest[end] {
                            b'A' => Some(Key::Up),
                            b'B' => Some(Key::Down),
                            b'C' => Some(Key::Right),
                            b'D' => Some(Key::Left),
                            _ => None,
                        };
                        (end + 1, key)
                    }
                    b']' => {
                        let terminator = rest.iter().enumerate().skip(2).find_map(|(i, &b)| {
                            if b == 7 {
                                Some((i, 1))
                            } else if b == 27 && rest.get(i + 1) == Some(&b'\\') {
                                Some((i, 2))
                            } else {
                                None
                            }
                        });
                        let Some((end, len)) = terminator else { break };
                        if let Ok(text) = std::str::from_utf8(&rest[2..end]) {
                            if let Some(rgb) =
                                text.strip_prefix("11;rgb:").and_then(parse_background)
                            {
                                self.background = Some(rgb);
                            }
                        }
                        (end + len, None)
                    }
                    _ => (1, None),
                };
                at += end;
                keys.extend(key);
                continue;
            }
            if rest[0].is_ascii() {
                let key = match rest[0] {
                    3 | 4 => Some(Key::Quit),
                    7 => Some(Key::Cancel),
                    8 | 127 => Some(Key::Backspace),
                    10 | 13 => Some(Key::Enter),
                    21 => Some(Key::Clear),
                    b' '..=b'~' => Some(Key::Char(rest[0] as char)),
                    _ => None,
                };
                keys.extend(key);
                at += 1;
                continue;
            }
            match std::str::from_utf8(rest) {
                Ok(text) => {
                    let c = text.chars().next().unwrap();
                    keys.push(Key::Char(c));
                    at += c.len_utf8();
                }
                Err(error) if error.valid_up_to() > 0 => {
                    let valid = std::str::from_utf8(&rest[..error.valid_up_to()]).unwrap();
                    let c = valid.chars().next().unwrap();
                    keys.push(Key::Char(c));
                    at += c.len_utf8();
                }
                Err(error) => {
                    if let Some(len) = error.error_len() {
                        at += len;
                    } else {
                        break;
                    }
                }
            }
        }
        self.pending.drain(..at);
        if self.pending.len() > 4096 {
            self.pending.clear();
        }
        keys
    }
}

fn parse_background(text: &str) -> Option<[u8; 3]> {
    let mut rgb = [0; 3];
    let mut parts = text.split('/');
    for out in &mut rgb {
        let part = parts.next()?;
        if !(1..=4).contains(&part.len()) {
            return None;
        }
        let value = u32::from_str_radix(part, 16).ok()?;
        let max = (1 << (4 * part.len())) - 1;
        *out = ((value * 255 + max / 2) / max) as u8;
    }
    parts.next().is_none().then_some(rgb)
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub cw: usize,
    pub ch: usize,
    pub name: &'static str,
    glyph: char,
}

impl Layout {
    pub fn new(cli: &Cli) -> Self {
        let (cw, ch, name) = if cli.num {
            (3, 2, "num")
        } else if cli.chunky {
            (4, 4, "chunky")
        } else if cli.mini.is_some() {
            (1, 2, "mini")
        } else if cli.full || cli.nocolour {
            (2, 2, "full")
        } else {
            (1, 1, "half")
        };
        let glyph = cli
            .mini
            .as_deref()
            .and_then(|s| s.chars().next())
            .filter(|c| c.width() == Some(1))
            .unwrap_or(' ');
        Self {
            cw,
            ch,
            name,
            glyph,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Colour {
    Ascii,
    Indexed,
    True,
}

impl Colour {
    pub fn new(cli: &Cli) -> Self {
        if cli.nocolour {
            Self::Ascii
        } else if cli.c256 {
            Self::Indexed
        } else {
            Self::True
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ascii => "ascii",
            Self::Indexed => "256",
            Self::True => "24bit",
        }
    }
    fn code(self, rgb: [u8; 3]) -> i32 {
        let [r, g, b] = rgb.map(i32::from);
        match self {
            Self::Ascii => -1,
            Self::Indexed => {
                16 + ((r * 10 + 255) / 510) * 36 + ((g * 10 + 255) / 510) * 6 + (b * 10 + 255) / 510
            }
            Self::True => (r << 16) | (g << 8) | b,
        }
    }
    fn sgr(self, out: &mut String, ground: u8, code: i32) {
        match self {
            Self::True => {
                let _ = write!(
                    out,
                    "{ground};2;{};{};{}",
                    code >> 16,
                    (code >> 8) & 255,
                    code & 255
                );
            }
            Self::Indexed => {
                let _ = write!(out, "{ground};5;{code}");
            }
            Self::Ascii => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Cell {
    fg: i32,
    bg: i32,
    glyph: u8,
}

pub struct Renderer {
    pub layout: Layout,
    pub colour: Colour,
    previous: Vec<Cell>,
    current: Vec<Cell>,
    status: String,
}

impl Renderer {
    pub fn new(cli: &Cli) -> Self {
        Self {
            layout: Layout::new(cli),
            colour: Colour::new(cli),
            previous: Vec::new(),
            current: Vec::new(),
            status: String::new(),
        }
    }

    pub fn invalidate(&mut self) {
        self.previous.clear();
    }

    pub fn render(
        &mut self,
        out: &mut String,
        grid: &Grid,
        pixels: &[Pixel],
        status: &str,
        cols: usize,
    ) {
        let layout = self.layout;
        let colour = self.colour;
        let numeric = layout.name == "num";
        let half = layout.name == "half";
        let ascii = matches!(colour, Colour::Ascii);
        self.current.clear();
        if half {
            for row in (0..grid.height).step_by(2) {
                let top = &pixels[row * grid.width..][..grid.width];
                let bottom = &pixels[(row + 1).min(grid.height - 1) * grid.width..][..grid.width];
                self.current
                    .extend(top.iter().zip(bottom).map(|(top, bottom)| {
                        let fg = colour.code(top.rgb);
                        let bg = colour.code(bottom.rgb);
                        if fg == bg {
                            Cell {
                                fg: -1,
                                bg,
                                glyph: 0,
                            }
                        } else {
                            Cell { fg, bg, glyph: 1 }
                        }
                    }));
            }
        } else {
            for row in pixels.chunks_exact(grid.width) {
                for _ in 0..(layout.ch / 2).max(1) {
                    self.current.extend(row.iter().map(|pixel| {
                        let code = colour.code(pixel.rgb);
                        let (fg, bg) = if numeric || layout.glyph != ' ' {
                            (code, -1)
                        } else {
                            (-1, code)
                        };
                        let glyph = if numeric {
                            pixel.phase
                        } else if ascii {
                            (pixel.rgb.iter().map(|v| u16::from(*v)).sum::<u16>() / 77).min(9) as u8
                        } else {
                            0
                        };
                        Cell { fg, bg, glyph }
                    }));
                }
            }
        }
        let full = self.previous.len() != self.current.len()
            || self
                .previous
                .iter()
                .zip(&self.current)
                .filter(|(a, b)| a != b)
                .count()
                * 5
                > self.current.len() * 3;
        let mut colours = (-1, -1);
        let mut reset = false;
        for (y, row) in self.current.chunks_exact(grid.width).enumerate() {
            let mut drawing = false;
            for (x, cell) in row.iter().enumerate() {
                if !full && *cell == self.previous[y * grid.width + x] {
                    drawing = false;
                    continue;
                }
                if !reset {
                    out.push_str("\x1b[0m");
                    reset = true;
                }
                if !drawing {
                    let _ = write!(out, "{CSI}{};{}H", y + 1, x * layout.cw + 1);
                    drawing = true;
                }
                let fg = cell.fg != -1 && cell.fg != colours.0;
                let bg = cell.bg != -1 && cell.bg != colours.1;
                if fg || bg {
                    out.push_str(CSI);
                    if fg {
                        colour.sgr(out, 38, cell.fg);
                        colours.0 = cell.fg;
                    }
                    if fg && bg {
                        out.push(';');
                    }
                    if bg {
                        colour.sgr(out, 48, cell.bg);
                        colours.1 = cell.bg;
                    }
                    out.push('m');
                }
                if numeric {
                    let _ = write!(out, "{:>width$}", cell.glyph, width = layout.cw);
                } else if half {
                    out.push(if cell.glyph == 0 { ' ' } else { '▀' });
                } else {
                    let c = if ascii {
                        b" .:-=+*#%@"[cell.glyph as usize] as char
                    } else {
                        layout.glyph
                    };
                    out.extend(std::iter::repeat(c).take(layout.cw));
                }
            }
        }
        let status = clip(status, cols);
        if full || status != self.status {
            let _ = write!(
                out,
                "{CSI}{};1H{CSI}0;2m{status}{CSI}0m{CSI}K",
                self.current.len() / grid.width + 1
            );
            self.status = status;
        } else if reset {
            out.push_str("\x1b[0m");
        }
        std::mem::swap(&mut self.previous, &mut self.current);
    }
}

pub fn clip(text: &str, cols: usize) -> String {
    let mut width = 0;
    text.chars()
        .filter(|c| !c.is_control())
        .take_while(|&c| {
            width += c.width().unwrap_or(0);
            width <= cols
        })
        .collect()
}

pub fn lines(entries: impl IntoIterator<Item = impl AsRef<str>>, cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for entry in entries {
        let mut line = String::new();
        let mut used = 0;
        for word in entry.as_ref().split_whitespace() {
            let width = word.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>();
            if used > 0 && used + 1 + width > cols {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            for c in word.chars().filter(|c| !c.is_control()) {
                let width = c.width().unwrap_or(0);
                if used + width > cols && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(c);
                used += width;
            }
        }
        lines.push(line);
    }
    lines
}

pub fn row(frame: &mut String, y: usize, text: &str, cols: usize, reverse: bool, clear: bool) {
    let text = clip(text, cols);
    let _ = write!(frame, "{CSI}{y};1H{CSI}0m");
    if clear {
        frame.push_str("\x1b[2K");
    }
    if reverse {
        frame.push_str("\x1b[7m");
    }
    let _ = write!(frame, "{text}{CSI}0m");
}
