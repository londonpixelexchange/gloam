mod audio;
mod config;
mod data;
mod reaction;
mod shader;
mod terminal;

use anyhow::{bail, ensure, Context, Result};
use audio::{expand_sources, is_url, short_name, Playback};
use clap::Parser;
use config::{expand_home, hex_colour, Cli, Preset, Route, Settings, BUNDLED};
use data::*;
use reaction::{builtin_routes, ease, Analyser, Input, Reactor};
use shader::{base_values, default_vignette, values_with_offsets, Frame, Grid, WavePhases};
use std::{
    collections::BTreeMap,
    io,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use terminal::{lines, row, Key, Keys, Renderer, Terminal};

#[derive(Clone, Copy)]
struct Vignette {
    width: f64,
    remembered: f64,
}

struct Visual {
    shader: usize,
    palette: usize,
    starting_palette: Option<usize>,
    hold: bool,
    starting_hold: Option<bool>,
    react: f64,
    band: usize,
    effect: usize,
    routes: Vec<Route>,
    builtin: Vec<Route>,
    bases: [BTreeMap<String, f64>; SHADERS.len()],
    speed: f64,
    hue: f64,
    brightness: f64,
    colour: Option<f64>,
    white: Option<f64>,
    background: Option<String>,
    vignettes: [Vignette; SHADERS.len()],
    reactor: Reactor,
    time: f64,
    wave_phases: WavePhases,
    sphere_gain: f64,
    next_palette: Option<(usize, f64)>,
    change_at: Instant,
}

impl Visual {
    fn new(preset: Preset, saved_shader: Option<usize>) -> Self {
        let s = preset.settings;
        let shader = s
            .shader
            .as_deref()
            .map(|name| index(&SHADERS, name))
            .unwrap_or(usize::from(!s.routes.is_empty()));
        let starting_palette = s
            .palette
            .as_deref()
            .and_then(|name| PALETTES.iter().position(|p| p.0 == name));
        let mut vignettes = std::array::from_fn(|i| {
            let default = default_vignette(i);
            let width = s.vignette.unwrap_or(default);
            let remembered = if width > 0.0 {
                width
            } else if default > 0.0 {
                default
            } else {
                0.45
            };
            Vignette { width, remembered }
        });
        let key = vignette_key(shader);
        if vignettes[key].width == 0.0 {
            if let Some(width) = preset.remembered_vignette {
                vignettes[key].remembered = width;
            }
        }
        let speed = s.speed.unwrap_or(1.0).max(0.1);
        let band = s
            .react_band
            .as_deref()
            .map_or(0, |name| index(&BANDS, name));
        let effect = s
            .react_effect
            .as_deref()
            .map_or(0, |name| index(&EFFECTS, name));
        let mut bases = std::array::from_fn(|_| BTreeMap::new());
        bases[saved_shader.unwrap_or(shader)] = preset.base_levels;
        Self {
            shader,
            palette: starting_palette.unwrap_or_else(|| initial_palette(shader)),
            starting_palette,
            hold: s.hold.unwrap_or(shader > 0),
            starting_hold: s.hold,
            react: s.react.unwrap_or(1.6).clamp(0.0, 10.0),
            band,
            effect,
            routes: s.routes,
            builtin: builtin_routes(shader, band, effect),
            bases,
            speed,
            hue: s.hue.unwrap_or_default().rem_euclid(360.0),
            brightness: s.brightness.unwrap_or(100.0).clamp(20.0, 200.0),
            colour: s.colour.map(|v| v.clamp(0.0, 1.5)),
            white: s.white.map(|v| v.clamp(0.0, 1.0)),
            background: s.background,
            vignettes,
            reactor: Reactor::default(),
            time: 0.0,
            wave_phases: [[0.0; 3]; 2],
            sphere_gain: speed.min(1.0),
            next_palette: None,
            change_at: Instant::now() + Duration::from_secs(5),
        }
    }

    fn vignette(&self) -> Vignette {
        self.vignettes[vignette_key(self.shader)]
    }

    fn needs_background(&self) -> bool {
        self.background.is_none()
            && (self.vignette().width > 0.0
                || (self.shader > 0
                    && (self
                        .routes
                        .iter()
                        .chain(&self.builtin)
                        .any(|r| r.parameter == VIGNETTE)
                        || self.bases[self.shader]
                            .get("vignette")
                            .is_some_and(|v| *v > 0.0))))
    }

    fn palette_clock(&mut self) {
        self.next_palette = None;
        self.change_at = Instant::now() + Duration::from_secs(5);
    }

    fn switch_shader(&mut self, step: i32) {
        self.shader = cycle(self.shader, step, SHADERS.len());
        self.palette = self
            .starting_palette
            .unwrap_or_else(|| initial_palette(self.shader));
        self.hold = self.starting_hold.unwrap_or(self.shader > 0);
        self.builtin = builtin_routes(self.shader, self.band, self.effect);
        self.wave_phases = [[0.0; 3]; 2];
        self.time = 0.0;
        self.palette_clock();
    }

    fn settings(&self) -> Settings {
        Settings {
            shader: Some(SHADERS[self.shader].to_owned()),
            palette: Some(PALETTES[self.palette].0.to_owned()),
            hold: Some(self.hold),
            react: Some(self.react),
            react_band: Some(BANDS[self.band].to_owned()),
            react_effect: Some(EFFECTS[self.effect].to_owned()),
            speed: Some(self.speed),
            hue: Some(self.hue),
            brightness: Some(self.brightness),
            colour: self.colour,
            white: self.white,
            vignette: Some(self.vignette().width),
            background: self.background.clone(),
            routes: self.routes.clone(),
        }
    }

    fn save(&self, path: &str) -> Result<()> {
        let mut preset = Preset::default();
        preset.settings = self.settings();
        preset.remembered_vignette = Some(self.vignette().remembered);
        preset.base_levels = self.bases[self.shader].clone();
        preset.save(path)
    }

    fn editable_routes(&self) -> Vec<Route> {
        if !self.routes.is_empty() {
            self.routes.clone()
        } else if !self.builtin.is_empty() {
            self.builtin.clone()
        } else {
            vec![Route {
                parameter: PHASE,
                source: self.band,
                depth: 1.8,
            }]
        }
    }

    fn base(&self, param: usize) -> f64 {
        let name = PARAMETERS[param].0;
        self.bases[self.shader]
            .get(name)
            .copied()
            .unwrap_or_else(|| base_values(self.shader, self.colour, self.vignette().width)[param])
    }

    fn paint(
        &mut self,
        grid: &Grid,
        pixels: &mut Vec<shader::Pixel>,
        an: &Analyser,
        dt: f64,
        now: Instant,
        background: [u8; 3],
    ) {
        let mut amount = self.react;
        if self.shader == 1 {
            self.sphere_gain = ease(self.sphere_gain, self.speed.min(1.0), dt, 0.18);
            amount *= self.sphere_gain;
        }
        let mut reaction = self.reactor.update(
            an,
            Input {
                dt,
                shader: self.shader,
                band: self.band,
                effect: self.effect,
                amount,
                custom: &self.routes,
                builtin: &self.builtin,
            },
        );
        let width = self.vignette().width;
        let base = base_values(self.shader, self.colour, width);
        for (name, value) in &self.bases[self.shader] {
            if let Some(i) = config::parameter(name) {
                reaction.offsets[i] += value - base[i];
            }
        }
        let values = values_with_offsets(&base, &reaction.offsets);
        let advance = values[SPEED] * dt * self.speed * reaction.pace;
        self.time += advance;
        if self.shader > 0 {
            let lab = &LAB_BASES[self.shader - 1];
            for (row, start) in [WAVE_RATE_R, CARRIER_RATE_R].into_iter().enumerate() {
                for channel in 0..3 {
                    let i = start + channel;
                    self.wave_phases[row][channel] = (self.wave_phases[row][channel]
                        + advance * (values[i] - lab[i]))
                        .rem_euclid(std::f64::consts::TAU);
                }
            }
        }
        if let Some((next, sweep)) = self.next_palette.as_mut() {
            *sweep += dt / 4.5;
            if *sweep >= 1.0 {
                self.palette = *next;
                self.palette_clock();
            }
        } else if !self.hold && now >= self.change_at {
            self.next_palette = Some(((self.palette + 1) % PALETTES.len(), 0.0));
        }
        grid.paint(
            Frame {
                shader: self.shader,
                values: &values,
                time: self.time,
                palette: self.palette,
                next: self.next_palette,
                hue: self.hue,
                brightness: self.brightness,
                keep_hue: self
                    .white
                    .map_or(if self.shader == 0 { 0.5 } else { 0.0 }, |white| {
                        1.0 - white
                    }),
                vignette: width,
                background,
                shape: reaction.shape,
                gain: reaction.gain,
                wave_phases: self.wave_phases,
            },
            pixels,
        );
    }
}

fn index(choices: &[&str], name: &str) -> usize {
    choices.iter().position(|&s| s == name).unwrap()
}

fn cycle(current: usize, step: i32, count: usize) -> usize {
    (current as i32 + step).rem_euclid(count as i32) as usize
}

fn vignette_key(shader: usize) -> usize {
    if matches!(shader, 1 | 3) {
        shader
    } else {
        0
    }
}

fn initial_palette(shader: usize) -> usize {
    if shader != 0 {
        return 0;
    }
    let sample = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    sample as usize % PALETTES.len()
}

fn bundled_index(path: &str) -> Option<usize> {
    let requested = expand_home(path).canonicalize().ok()?;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("presets");
    BUNDLED.iter().position(|(name, _)| {
        dir.join(format!("{name}.json"))
            .canonicalize()
            .ok()
            .as_ref()
            == Some(&requested)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Visualiser,
    Help,
    Settings,
    Editor,
}

#[derive(Default)]
struct TextInput {
    text: String,
    error: String,
}

impl TextInput {
    fn edit(&mut self, key: Key, limit: usize) {
        match key {
            Key::Char(c) if !c.is_control() && self.text.len() < limit => self.text.push(c),
            Key::Backspace => {
                self.text.pop();
            }
            Key::Clear => self.text.clear(),
            _ => return,
        }
        self.error.clear();
    }

    fn preview(&self, cols: usize) -> String {
        let count = self.text.chars().count();
        let visible = cols.saturating_sub(4).max(1);
        if count > visible {
            format!(
                "> …{}_",
                self.text.chars().skip(count - visible).collect::<String>()
            )
        } else {
            format!("> {}_", self.text)
        }
    }
}

struct Prompt {
    save: bool,
    input: TextInput,
}

#[derive(Default)]
struct Editor {
    index: usize,
    draft: Option<TextInput>,
    adding: bool,
}

struct App {
    visual: Visual,
    audio: Playback,
    sources: Vec<String>,
    source: usize,
    retry: Option<Instant>,
    view: View,
    editor: Editor,
    prompt: Option<Prompt>,
    bundle: Option<usize>,
    note: String,
    note_until: Instant,
    info_until: Instant,
    now_playing: bool,
    page: usize,
    redraw: bool,
    quitting: bool,
}

impl App {
    fn note(&mut self, note: impl Into<String>) {
        self.note = note.into();
        self.note_until = Instant::now() + Duration::from_millis(2500);
    }

    fn open_source(&mut self) {
        self.retry = None;
        self.audio.play(self.sources[self.source].clone());
    }

    fn change_view(&mut self, target: View) {
        self.view = if self.view == target {
            View::Visualiser
        } else {
            target
        };
        self.page = 0;
        self.redraw = true;
        self.note_until = Instant::now();
    }

    fn apply_preset(&mut self, preset: Preset, bundle: Option<usize>) {
        let old = std::mem::take(&mut self.visual.bases);
        self.visual = Visual::new(preset, None);
        for (index, levels) in old.into_iter().enumerate() {
            if index != self.visual.shader {
                self.visual.bases[index] = levels;
            }
        }
        self.bundle = bundle;
        self.editor = Editor::default();
        if self.visual.shader == 0 && self.view == View::Editor {
            self.view = View::Visualiser;
        }
        self.redraw = true;
    }

    fn handle_prompt(&mut self, key: Key, mut prompt: Prompt) {
        match key {
            Key::Cancel => {
                self.redraw = true;
                return;
            }
            Key::Enter => {
                let path = &prompt.input.text;
                let result = if path.trim().is_empty() {
                    Err(anyhow::anyhow!("Enter a filename or path."))
                } else if prompt.save {
                    self.visual.save(path)
                } else {
                    Preset::read(path).map(|p| self.apply_preset(p, bundled_index(path)))
                };
                match result {
                    Ok(()) => {
                        self.note(format!(
                            "{} {path}",
                            if prompt.save { "Saved" } else { "Loaded" }
                        ));
                        self.redraw = true;
                        return;
                    }
                    Err(error) => {
                        prompt.input.error = if error
                            .downcast_ref::<io::Error>()
                            .is_some_and(|e| e.kind() == io::ErrorKind::AlreadyExists)
                        {
                            "That file already exists. Choose another name.".into()
                        } else {
                            format!("{error:#}")
                        };
                    }
                }
            }
            _ => prompt.input.edit(key, 4096),
        }
        self.prompt = Some(prompt);
    }

    fn start_prompt(&mut self, save: bool) {
        self.prompt = Some(Prompt {
            save,
            input: TextInput::default(),
        });
        self.note_until = Instant::now();
    }

    fn handle_editor(&mut self, key: Key) {
        let mut routes = self.visual.editable_routes();
        if let Some(mut draft) = self.editor.draft.take() {
            match key {
                Key::Cancel => {
                    self.editor.index = self.editor.index.min(routes.len() - 1);
                    return;
                }
                Key::Enter => match draft.text.parse::<Route>() {
                    Ok(route) => {
                        if self.editor.adding {
                            if self.visual.routes.is_empty() {
                                routes.clear();
                            }
                            self.editor.index = routes.len();
                            routes.push(route);
                        } else {
                            routes[self.editor.index] = route;
                        }
                        self.visual.routes = routes;
                        return;
                    }
                    Err(error) => draft.error = error,
                },
                _ => draft.edit(key, 128),
            }
            self.editor.draft = Some(draft);
            return;
        }
        self.editor.index = self.editor.index.min(routes.len() - 1);
        let i = self.editor.index;
        let param = routes[i].parameter;
        let (name, lo, hi) = PARAMETERS[param];
        match key {
            Key::Char('q' | 'x' | 'u') => self.change_view(View::Editor),
            Key::Char('?') => self.change_view(View::Help),
            Key::Char('s') => self.change_view(View::Settings),
            Key::Char('w' | 'l') => self.start_prompt(key == Key::Char('w')),
            Key::Char('r' | 'R') => self.change_react(key == Key::Char('r')),
            Key::Char('j' | 'k') | Key::Up | Key::Down => {
                self.editor.index = cycle(
                    i,
                    if matches!(key, Key::Char('j') | Key::Down) {
                        1
                    } else {
                        -1
                    },
                    routes.len(),
                );
            }
            Key::Char('n') => {
                self.editor.adding = true;
                self.editor.draft = Some(TextInput::default());
            }
            Key::Enter => {
                self.editor.adding = false;
                self.editor.draft = Some(TextInput {
                    text: routes[i].to_string(),
                    error: String::new(),
                });
            }
            Key::Char('d') => {
                routes.remove(i);
                self.visual.routes = routes;
                self.editor.index = i.min(self.visual.editable_routes().len() - 1);
            }
            Key::Char('p' | 'P') => {
                routes[i].retarget(cycle(
                    param,
                    if key == Key::Char('p') { 1 } else { -1 },
                    PARAMETERS.len(),
                ));
                self.visual.routes = routes;
            }
            Key::Char('a' | 'A') => {
                routes[i].source = cycle(
                    routes[i].source,
                    if key == Key::Char('a') { 1 } else { -1 },
                    SOURCES.len(),
                );
                self.visual.routes = routes;
            }
            Key::Char('+' | '=' | '-') => {
                let span = hi - lo;
                let step = mapping_step(span);
                routes[i].depth = rounded(
                    (routes[i].depth + if key == Key::Char('-') { -step } else { step })
                        .clamp(-span, span),
                );
                self.visual.routes = routes;
            }
            Key::Char('0') => {
                self.visual.bases[self.visual.shader].remove(name);
            }
            Key::Left | Key::Right | Key::Char('[' | ']') => {
                let step = mapping_step(hi - lo);
                let value = self.visual.base(param)
                    + if matches!(key, Key::Right | Key::Char(']')) {
                        step
                    } else {
                        -step
                    };
                self.visual.bases[self.visual.shader]
                    .insert(name.to_owned(), rounded(value.clamp(lo, hi)));
            }
            _ => {}
        }
    }

    fn change_react(&mut self, up: bool) {
        let current = self.visual.react;
        let next = if up {
            LEVELS
                .iter()
                .find(|(value, _)| *value > current + 1e-9)
                .unwrap_or(&LEVELS[8])
        } else {
            LEVELS
                .iter()
                .rev()
                .find(|(value, _)| *value < current - 1e-9)
                .unwrap_or(&LEVELS[0])
        };
        self.visual.react = next.0;
        self.note(format!("{} reaction", next.1));
    }

    fn handle(&mut self, key: Key) {
        if key == Key::Quit {
            self.quitting = true;
            return;
        }
        if let Some(prompt) = self.prompt.take() {
            self.handle_prompt(key, prompt);
            return;
        }
        if self.view == View::Editor {
            self.handle_editor(key);
            return;
        }
        let pager = matches!(self.view, View::Help | View::Settings);
        if pager {
            match key {
                Key::Left | Key::Char('b') => {
                    self.page = self.page.saturating_sub(1);
                    return;
                }
                Key::Right | Key::Char(' ' | 'f') => {
                    self.page = self.page.saturating_add(1);
                    return;
                }
                Key::Char('q' | 'x') => {
                    self.change_view(self.view);
                    return;
                }
                _ => {}
            }
        }
        if matches!(key, Key::Right | Key::Left) {
            let bundled = self.bundle.map_or(
                if key == Key::Right {
                    0
                } else {
                    BUNDLED.len() - 1
                },
                |i| cycle(i, if key == Key::Right { 1 } else { -1 }, BUNDLED.len()),
            );
            let (name, json) = BUNDLED[bundled];
            match Preset::from_json(json) {
                Ok(preset) => {
                    self.apply_preset(preset, Some(bundled));
                    self.note(format!("{name} preset"));
                }
                Err(error) => self.note(format!("Could not load {name}: {error:#}")),
            }
            return;
        }
        let c = match key {
            Key::Up => '0',
            Key::Down => '9',
            Key::Char(c) => c,
            _ => return,
        };
        let v = &mut self.visual;
        let step = if c.is_ascii_lowercase() { 1 } else { -1 };
        let note = match c {
            'q' => {
                self.quitting = true;
                return;
            }
            '?' => {
                self.change_view(View::Help);
                return;
            }
            's' => {
                self.change_view(View::Settings);
                return;
            }
            'u' if v.shader > 0 => {
                self.change_view(View::Editor);
                return;
            }
            'u' => "Select a lab shader with g to edit mappings".to_owned(),
            'w' | 'l' => {
                self.start_prompt(c == 'w');
                return;
            }
            'n' | 'b' => {
                self.source = cycle(
                    self.source,
                    if c == 'n' { 1 } else { -1 },
                    self.sources.len(),
                );
                self.open_source();
                return;
            }
            'g' | 'G' => {
                v.switch_shader(step);
                format!("{} shader", SHADERS[v.shader])
            }
            'p' | 'P' => {
                v.palette = if c == 'p' {
                    v.next_palette
                        .map_or(cycle(v.palette, step, PALETTES.len()), |next| next.0)
                } else {
                    cycle(v.palette, step, PALETTES.len())
                };
                v.palette_clock();
                palette_label(v)
            }
            'h' => {
                v.hold = !v.hold;
                v.change_at = Instant::now() + Duration::from_secs(5);
                palette_label(v)
            }
            'v' | '(' | ')' => {
                let vignette = &mut v.vignettes[vignette_key(v.shader)];
                vignette.width = if c == 'v' {
                    if vignette.width > 0.0 {
                        0.0
                    } else {
                        vignette.remembered
                    }
                } else {
                    let start = if vignette.width > 0.0 {
                        vignette.width
                    } else {
                        vignette.remembered
                    };
                    ((start + if c == ')' { 0.05 } else { -0.05 }) * 100.0)
                        .round()
                        .clamp(0.0, 100.0)
                        / 100.0
                };
                if vignette.width > 0.0 {
                    vignette.remembered = vignette.width;
                }
                if vignette.width > 0.0 {
                    format!("{:.2} vignette", vignette.width)
                } else {
                    "off vignette".into()
                }
            }
            '+' | '=' | '-' | '_' => {
                v.hue =
                    (v.hue + if matches!(c, '+' | '=') { 15.0 } else { -15.0 }).rem_euclid(360.0);
                format!("{:.0} degrees hue", v.hue)
            }
            '[' | ']' => {
                v.brightness =
                    (v.brightness + if c == ']' { 10.0 } else { -10.0 }).clamp(20.0, 200.0);
                format!("{:.0}% brightness", v.brightness)
            }
            '<' | '>' | ',' | '.' => {
                v.speed =
                    (v.speed * if matches!(c, '>' | '.') { 1.25 } else { 0.8 }).clamp(0.1, 10.0);
                format!("{:.2}x speed", v.speed)
            }
            '0' | '9' => {
                self.audio.volume =
                    (self.audio.volume + if c == '0' { 0.05 } else { -0.05 }).clamp(0.0, 2.0);
                self.audio.muted = false;
                format!("{:.0}% volume", self.audio.volume * 100.0)
            }
            'm' => {
                self.audio.muted = !self.audio.muted;
                if self.audio.muted {
                    "on mute".into()
                } else {
                    "off mute".into()
                }
            }
            'r' | 'R' => {
                self.change_react(c == 'r');
                return;
            }
            'a' | 'A' if v.shader > 0 && !v.routes.is_empty() => {
                let i = self.editor.index.min(v.routes.len() - 1);
                let route = &mut v.routes[i];
                route.source = cycle(route.source, step, SOURCES.len());
                format!(
                    "{} drives {}  (u edits mappings)",
                    SOURCES[route.source], PARAMETERS[route.parameter].0
                )
            }
            'e' | 'E' if v.shader > 0 && !v.routes.is_empty() => {
                "Custom modulation active  (u edits mappings)".into()
            }
            'a' | 'A' | 'e' | 'E' => {
                let label = if c.eq_ignore_ascii_case(&'a') {
                    v.band = cycle(v.band, step, BANDS.len());
                    v.reactor = Reactor::default();
                    format!("{} reaction band", BANDS[v.band])
                } else {
                    v.effect = cycle(v.effect, step, EFFECTS.len());
                    format!("{} reaction effect", EFFECTS[v.effect])
                };
                v.builtin = builtin_routes(v.shader, v.band, v.effect);
                label
            }
            '{' | '}' => {
                self.audio.ahead =
                    (self.audio.ahead + if c == '}' { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
                format!("{:.0}ms ahead", self.audio.ahead * 1000.0)
            }
            'i' => {
                self.info_until = Instant::now() + Duration::from_secs(6);
                return;
            }
            't' => {
                self.now_playing = !self.now_playing;
                self.info_until = Instant::now();
                format!("{} now playing", on_off(self.now_playing))
            }
            _ => return,
        };
        self.audio.set_controls();
        self.note(note);
    }

    fn status(&mut self, now: Instant) -> Result<Option<String>> {
        let (finished, played, state, title) = self.audio.status();
        let src = &self.sources[self.source];
        let label = if self.sources.len() > 1 {
            format!("[{}/{}] ", self.source + 1, self.sources.len())
        } else {
            String::new()
        };
        let name = short_name(src);
        let mut source_status = if state == "playing" {
            format!(
                " ♪ {label}{}{}",
                if title.is_empty() { name } else { &title },
                if self.audio.muted { "  (muted)" } else { "" }
            )
        } else {
            format!(" {label}{name}  {state}")
        };
        if let Some(retry) = self.retry {
            if now >= retry {
                self.open_source();
            } else {
                source_status.push_str(&format!(
                    "  (trying again in {}s)",
                    (retry - now).as_secs() + 1
                ));
            }
        } else if finished {
            if is_url(src) {
                self.retry = Some(now + Duration::from_secs(if played { 3 } else { 10 }));
            } else if self.source + 1 < self.sources.len() {
                if !played {
                    self.note(source_status.trim());
                }
                self.source += 1;
                self.open_source();
            } else if !played {
                bail!("{name}: {state}");
            } else {
                return Ok(None);
            }
        }
        if now < self.note_until {
            Ok(Some(self.note.clone()))
        } else if now < self.info_until {
            Ok(Some(self.audio.info()))
        } else if self.now_playing {
            Ok(Some(source_status))
        } else {
            Ok(Some(String::new()))
        }
    }

    fn panel(
        &mut self,
        dims: (usize, usize),
        options: &Cli,
        background: [u8; 3],
        renderer: &Renderer,
        now: Instant,
    ) -> String {
        let (cols, rows) = dims;
        let v = &self.visual;
        let (mut entries, title) = if self.view == View::Help {
            (lines(HELP.iter().copied(), cols), "Gloam keys (?)")
        } else {
            let width = v.vignette();
            let base = base_values(v.shader, v.colour, width.width);
            let label = LEVELS
                .iter()
                .find(|(level, _)| *level == v.react)
                .map_or("", |(_, label)| label);
            let mut items = vec![
                format!("Shader: {}", SHADERS[v.shader]),
                format!("Palette: {}", PALETTES[v.palette].0),
                format!("Palette hold: {}", on_off(v.hold)),
                format!(
                    "Vignette: {:.2}{}",
                    width.width,
                    if width.width == 0.0 {
                        format!(" (off; saved {:.2})", width.remembered)
                    } else {
                        String::new()
                    }
                ),
                format!("Hue: {:.0} degrees", v.hue),
                format!("Brightness: {:.0}%", v.brightness),
                format!("Colour speed: {:.2}x", v.speed),
                format!("Colour richness: {:.2}", base[SATURATION]),
                format!(
                    "Keep colour in highlights: {:.2}",
                    v.white
                        .map_or(if v.shader == 0 { 0.5 } else { 0.0 }, |white| 1.0 - white)
                ),
                format!("Reaction: {label} ({:.2})", v.react),
            ];
            if v.shader > 0 && !v.routes.is_empty() {
                items.extend(v.routes.iter().map(|route| format!("Modulation: {route}")));
            } else {
                items.extend([
                    format!("Reaction band: {}", BANDS[v.band]),
                    format!("Reaction effect: {}", EFFECTS[v.effect]),
                ]);
            }
            items.extend([
                format!("Volume: {:.0}%", self.audio.volume * 100.0),
                format!("Muted: {}", if self.audio.muted { "yes" } else { "no" }),
                format!("Picture ahead: {:.0}ms", self.audio.ahead * 1000.0),
                format!("FPS cap: {}", options.fps),
                format!("Layout: {}", renderer.layout.name),
                format!("Colour mode: {}", renderer.colour.name()),
                format!("Size: {cols}x{rows}"),
                format!("Synchronized updates: {}", on_off(!options.no_sync)),
                format!("Sound: {}", on_off(!options.no_sound)),
                format!("Now playing display: {}", on_off(self.now_playing)),
                format!("Vignette background: {background:?}"),
            ]);
            (lines(items, cols), "Gloam settings (s)")
        };
        if now < self.note_until {
            entries.splice(..0, lines([&self.note], cols));
        }
        let capacity = rows.saturating_sub(2).max(1);
        let pages = entries.len().div_ceil(capacity).max(1);
        self.page = self.page.min(pages - 1);
        let mut frame = String::new();
        row(&mut frame, 1, title, cols, true, true);
        for i in 0..capacity {
            row(
                &mut frame,
                i + 2,
                entries
                    .get(self.page * capacity + i)
                    .map_or("", String::as_str),
                cols,
                false,
                true,
            );
        }
        row(
            &mut frame,
            rows,
            &format!("{}/{}  Space/f next  b back  q close", self.page + 1, pages),
            cols,
            false,
            true,
        );
        frame
    }

    fn overlay(&self, frame: &mut String, cols: usize, rows: usize, an: &Analyser, now: Instant) {
        let entries = if let Some(prompt) = &self.prompt {
            vec![
                if prompt.save {
                    "Save preset as"
                } else {
                    "Load preset from"
                }
                .to_owned(),
                prompt.input.preview(cols),
                if prompt.input.error.is_empty() {
                    "Enter: confirm  Ctrl-U: clear  Ctrl-G: cancel".into()
                } else {
                    prompt.input.error.clone()
                },
            ]
        } else if self.view == View::Editor {
            if let Some(draft) = &self.editor.draft {
                vec![
                    draft.preview(cols),
                    if draft.error.is_empty() {
                        "Enter: apply  Ctrl-U: clear  Ctrl-G: cancel".into()
                    } else {
                        draft.error.clone()
                    },
                    "PARAM=SOURCE:DEPTH".into(),
                    format!("Sources: {}", SOURCES.join(", ")),
                ]
            } else {
                let routes = self.visual.editable_routes();
                let index = self.editor.index.min(routes.len() - 1);
                let route = routes[index];
                let kind = if !self.visual.routes.is_empty() {
                    "Custom"
                } else if !self.visual.builtin.is_empty() {
                    "Built-in"
                } else {
                    "Suggested"
                };
                let feedback = if now < self.note_until {
                    self.note.clone()
                } else if self.visual.react == 0.0 {
                    "Reaction off. Press r to turn it up.".into()
                } else {
                    format!(
                        "{kind}  |  {} input {:.0}%",
                        SOURCES[route.source],
                        an.input(route.source) * 100.0
                    )
                };
                vec![
                    format!(
                        "{}/{}  {route}  |  Base {}",
                        index + 1,
                        routes.len(),
                        self.visual.base(route.parameter)
                    ),
                    feedback,
                    "Right/Left or ]/[ base  0 reset  +/- depth  p/P parameter".into(),
                    "j/k map  a/A source  Enter edit  n add  d remove  w save  q close".into(),
                ]
            }
        } else {
            return;
        };
        let first = rows.saturating_sub(entries.len()) + 1;
        for (i, entry) in entries.iter().take(rows).enumerate() {
            row(frame, first + i, entry, cols, i == 0, true);
        }
    }
}

fn rounded(n: f64) -> f64 {
    (n * 1e12).round() / 1e12
}
fn mapping_step(span: f64) -> f64 {
    10.0_f64.powf((span / 40.0).log10().floor())
}
fn on_off(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}
fn palette_label(v: &Visual) -> String {
    format!(
        "{}{} palette",
        PALETTES[v.palette].0,
        if v.hold { " (held)" } else { "" }
    )
}

fn run(cli: Cli) -> Result<()> {
    if cli.list_mods {
        config::list_mods();
        return Ok(());
    }
    let mut preset = cli
        .preset
        .as_deref()
        .map(Preset::read)
        .transpose()?
        .unwrap_or_default();
    let saved_shader = preset
        .settings
        .shader
        .as_deref()
        .map(|name| index(&SHADERS, name));
    preset.apply_cli(&cli);
    if let Some(path) = &cli.save_preset {
        match expand_home(path).symlink_metadata() {
            Ok(_) => bail!("preset destination already exists: {path}"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("checking preset destination"),
        }
    }
    let ffmpeg = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .context("starting ffmpeg (install it with Homebrew or your package manager)")?;
    ensure!(ffmpeg.success(), "ffmpeg -version failed");
    let sources = expand_sources(&cli.sources)?;
    ensure!(!sources.is_empty(), "nothing to play");
    let now = Instant::now();
    let mut app = App {
        visual: Visual::new(preset, saved_shader),
        audio: Playback::new(
            !cli.no_sound,
            cli.latency.map(|ms| (ms / 1000.0).clamp(0.0, 2.0)),
            f64::from(cli.volume.clamp(0, 200)) / 100.0,
            (cli.ahead / 1000.0).clamp(0.0, 1.0),
        ),
        sources,
        source: 0,
        retry: None,
        view: if cli.settings {
            View::Settings
        } else {
            View::Visualiser
        },
        editor: Editor::default(),
        prompt: None,
        bundle: cli.preset.as_deref().and_then(bundled_index),
        note: String::new(),
        note_until: now,
        info_until: now,
        now_playing: !cli.no_now_playing,
        page: 0,
        redraw: true,
        quitting: false,
    };
    let mut term = Terminal::open(!cli.no_sync)?;
    app.open_source();
    let result = event_loop(&mut app, &cli, &mut term);
    drop(term);
    result?;
    if let Some(path) = &cli.save_preset {
        app.visual.save(path)?;
    }
    Ok(())
}

fn event_loop(app: &mut App, cli: &Cli, term: &mut Terminal) -> Result<()> {
    let mut keys = Keys::default();
    let mut renderer = Renderer::new(cli);
    let mut an = Analyser::default();
    let start = Instant::now();
    let mut last = start;
    let mut due = start;
    let tick = Duration::from_secs_f64((1.0 / cli.fps).clamp(0.000_001, 86_400.0));
    let mut queried = false;
    let mut dims = (0, 0);
    let mut grid = Grid::new(4, 4, renderer.layout.cw, renderer.layout.ch);
    let mut pixels = Vec::new();
    let mut frame = String::new();
    let mut previous_panel = String::new();
    let mut initial = true;
    loop {
        let now = Instant::now();
        let wait = due
            .saturating_duration_since(now)
            .min(Duration::from_millis(50));
        let events = term.read(wait, &mut keys)?;
        let has_events = !events.is_empty();
        for key in events {
            app.handle(key);
        }
        if app.quitting || terminal::interrupted() {
            break;
        }
        if !queried && app.visual.needs_background() {
            term.query_background()?;
            queried = true;
        }
        let now = Instant::now();
        let Some(mut status) = app.status(now)? else {
            break;
        };
        if now.duration_since(start) < Duration::from_secs(6)
            && app.now_playing
            && now >= app.note_until
        {
            status = format!("? help  s settings  |  {status}");
        }
        let next_dims = cli.size.unwrap_or_else(|| term.size());
        let resized = dims != next_dims;
        if now < due && !resized && !has_events && !initial {
            continue;
        }
        if resized {
            ensure!(
                next_dims.0 * next_dims.1 <= 2_000_000,
                "terminal dimensions are too large"
            );
            dims = next_dims;
            grid = Grid::new(dims.0, dims.1, renderer.layout.cw, renderer.layout.ch);
        }
        let redraw = resized || std::mem::take(&mut app.redraw);
        if redraw {
            renderer.invalidate();
            previous_panel.clear();
        }
        let dt = now.duration_since(last).as_secs_f64().min(0.25);
        an.update(
            &app.audio.samples(),
            dt,
            now.duration_since(start).as_secs_f64(),
        );
        last = now;
        if now >= due || initial {
            due = now + tick;
        }
        initial = false;
        let background = app
            .visual
            .background
            .as_deref()
            .and_then(hex_colour)
            .or(keys.background)
            .unwrap_or([0; 3]);
        frame.clear();
        if matches!(app.view, View::Help | View::Settings) {
            let panel = app.panel(dims, cli, background, &renderer, now);
            if panel != previous_panel {
                frame.push_str(&panel);
                previous_panel = panel;
            }
        } else {
            app.visual
                .paint(&grid, &mut pixels, &an, dt, now, background);
            renderer.render(
                &mut frame,
                &grid,
                &pixels,
                if app.view == View::Editor {
                    ""
                } else {
                    &status
                },
                dims.0,
            );
        }
        app.overlay(&mut frame, dims.0, dims.1, &an, now);
        term.write_frame(&frame, redraw)?;
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run(Cli::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gloam: {error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
