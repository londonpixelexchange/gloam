use crate::data::*;
use anyhow::{bail, ensure, Context, Result};
use clap::{builder::PossibleValuesParser, Parser};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fmt, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

const BUNDLED: &[(&str, &str)] = &[
    ("afterglow", include_str!("../presets/afterglow.json")),
    ("blacklight", include_str!("../presets/blacklight.json")),
    ("ionosphere", include_str!("../presets/ionosphere.json")),
    ("magma", include_str!("../presets/magma.json")),
    ("orb", include_str!("../presets/orb.json")),
    (
        "squash-sphere",
        include_str!("../presets/squash-sphere.json"),
    ),
    (
        "stripe-a-delic",
        include_str!("../presets/stripe-a-delic.json"),
    ),
    ("ultrasphere", include_str!("../presets/ultrasphere.json")),
    ("wormhole", include_str!("../presets/wormhole.json")),
];

#[derive(Parser)]
#[command(
    about,
    version,
    after_help = "While playing, press ? for keyboard help or s for current settings."
)]
pub struct Cli {
    /// Streams, files or playlists
    #[arg(required_unless_present = "list_mods", value_name = "URL_OR_FILE")]
    pub sources: Vec<String>,
    /// Visualiser shader (sphere with --mod, otherwise default)
    #[arg(long, value_parser = PossibleValuesParser::new(SHADERS))]
    pub shader: Option<String>,
    /// Starting palette (random for default, powder for lab shaders)
    #[arg(long, value_parser = PossibleValuesParser::new(PALETTES.map(|p| p.0)))]
    pub palette: Option<String>,
    /// Stay on the palette
    #[arg(long, conflicts_with = "cycle")]
    pub hold: bool,
    /// Automatically change palettes
    #[arg(long)]
    pub cycle: bool,
    /// Reaction strength (0 to 10, or a name such as subtle, normal or wild)
    #[arg(long, value_name = "LEVEL", value_parser = reaction)]
    pub react: Option<f64>,
    /// Which part of the audio drives the reaction
    #[arg(long, value_parser = PossibleValuesParser::new(BANDS))]
    pub react_band: Option<String>,
    /// What the reaction changes on screen
    #[arg(long, value_parser = PossibleValuesParser::new(EFFECTS))]
    pub react_effect: Option<String>,
    /// Map an audio source to a shader parameter (repeatable)
    #[arg(long = "mod", value_name = "PARAM=SOURCE:DEPTH")]
    pub routes: Vec<Route>,
    /// List modulation sources and parameter ranges
    #[arg(long)]
    pub list_mods: bool,
    /// Load a bundled preset by name or a saved preset from a file
    #[arg(long, value_name = "NAME_OR_FILE")]
    pub preset: Option<String>,
    /// Save final visualiser settings to a new file on exit
    #[arg(long, value_name = "FILE")]
    pub save_preset: Option<String>,
    /// How far the picture runs ahead of the sound
    #[arg(long, default_value = "130", value_name = "MS", value_parser = finite)]
    pub ahead: f64,
    /// Volume in percent, 0 to 200
    #[arg(long, default_value = "100", allow_negative_numbers = true)]
    pub volume: i32,
    /// Colour richness
    #[arg(long, value_parser = finite)]
    pub colour: Option<f64>,
    /// Amount of white in clipped highlights (0 to 1)
    #[arg(long, value_parser = finite)]
    pub white: Option<f64>,
    /// Show the picture without playing the sound
    #[arg(long)]
    pub no_sound: bool,
    /// Override estimated sound output latency
    #[arg(long, value_name = "MS", value_parser = finite)]
    pub latency: Option<f64>,
    /// Whole-character cells, two columns each
    #[arg(long)]
    pub full: bool,
    /// Whole-character cells, one column each, optionally drawn as C
    #[arg(long, num_args = 0..=1, default_missing_value = " ", value_name = "C")]
    pub mini: Option<String>,
    /// Show each cell's place in the colour cycle, 0-99
    #[arg(long)]
    pub num: bool,
    /// Big cells, four columns by two rows
    #[arg(long)]
    pub chunky: bool,
    /// Use 256 colours
    #[arg(long = "256")]
    pub c256: bool,
    /// Use ASCII instead of colour
    #[arg(long, visible_alias = "nocolor")]
    pub nocolour: bool,
    /// Maximum frames per second
    #[arg(long, default_value = "30", value_parser = fps)]
    pub fps: f64,
    /// Disable synchronized terminal updates
    #[arg(long)]
    pub no_sync: bool,
    /// Multiplier for the shader's animation speed
    #[arg(long, value_parser = finite)]
    pub speed: Option<f64>,
    /// Fixed size in terminal characters
    #[arg(long, value_name = "WxH", value_parser = size)]
    pub size: Option<(usize, usize)>,
    /// Rotate the colours by this many degrees
    #[arg(long, allow_negative_numbers = true, value_parser = finite)]
    pub hue: Option<f64>,
    /// Brightness in percent, 20 to 200
    #[arg(long, allow_negative_numbers = true)]
    pub brightness: Option<i32>,
    /// Edge fade width from 0 (off) to 1
    #[arg(long, num_args = 0..=1, default_missing_value = "0.45", value_parser = width)]
    pub vignette: Option<f64>,
    /// Override the vignette background with a hex colour
    #[arg(long, value_name = "HEX", value_parser = colour_text)]
    pub background: Option<String>,
    /// Start with the settings panel open
    #[arg(long)]
    pub settings: bool,
    /// Hide the track display initially
    #[arg(long)]
    pub no_now_playing: bool,
}

fn finite(value: &str) -> Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| "expected a finite number".into())
}

fn fps(value: &str) -> Result<f64, String> {
    finite(value).and_then(|n| {
        if n > 0.0 {
            Ok(n)
        } else {
            Err("FPS must be greater than zero".into())
        }
    })
}

fn width(value: &str) -> Result<f64, String> {
    finite(value).and_then(|n| {
        if (0.0..=1.0).contains(&n) {
            Ok(n)
        } else {
            Err("vignette width must be between 0 and 1".into())
        }
    })
}

fn reaction(value: &str) -> Result<f64, String> {
    LEVELS
        .iter()
        .find(|(_, name)| *name == value)
        .map(|(level, _)| Ok(*level))
        .unwrap_or_else(|| finite(value).map(|n| n.clamp(0.0, 10.0)))
}

fn size(value: &str) -> Result<(usize, usize), String> {
    let parse = || {
        let (w, h) = value.split_once(['x', 'X'])?;
        Some((
            w.parse::<i32>().ok()?.clamp(4, 65535) as usize,
            h.parse::<i32>().ok()?.clamp(4, 65535) as usize,
        ))
    };
    parse().ok_or_else(|| "expected WxH, like 60x20".into())
}

fn colour_text(value: &str) -> Result<String, String> {
    hex_colour(value)
        .map(|rgb| format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
        .ok_or_else(|| "expected a colour like '#1e2030'".into())
}

pub fn hex_colour(value: &str) -> Option<[u8; 3]> {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let packed = u32::from_str_radix(value, 16).ok()?;
    Some([(packed >> 16) as u8, (packed >> 8) as u8, packed as u8])
}

pub fn expand_home(value: &str) -> PathBuf {
    if value == "~" || value.starts_with("~/") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(value.get(2..).unwrap_or_default());
        }
    }
    PathBuf::from(value)
}

pub fn parameter(name: &str) -> Option<usize> {
    PARAMETERS.iter().position(|p| p.0 == name)
}

pub fn depth_scale(index: usize) -> f64 {
    let (_, lo, hi) = PARAMETERS[index];
    [1.8, 0.18, 0.85]
        .get(index)
        .copied()
        .unwrap_or(0.1 * (hi - lo))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Route {
    pub parameter: usize,
    pub source: usize,
    pub depth: f64,
}

impl Route {
    pub fn retarget(&mut self, index: usize) {
        let (_, lo, hi) = PARAMETERS[index];
        self.depth =
            (self.depth * depth_scale(index) / depth_scale(self.parameter)).clamp(lo - hi, hi - lo);
        self.parameter = index;
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}={}:{}",
            PARAMETERS[self.parameter].0, SOURCES[self.source], self.depth
        )
    }
}

impl FromStr for Route {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("expected PARAM=SOURCE:DEPTH, got {value:?}. See --list-mods");
        let (name, mapping) = value.split_once('=').ok_or_else(invalid)?;
        let (source, depth) = mapping.split_once(':').ok_or_else(invalid)?;
        let parameter = parameter(name)
            .ok_or_else(|| format!("unknown shader parameter {name:?}. See --list-mods"))?;
        let source = SOURCES
            .iter()
            .position(|s| *s == source)
            .ok_or_else(invalid)?;
        let (_, lo, hi) = PARAMETERS[parameter];
        let depth = finite(depth)
            .ok()
            .filter(|n| n.abs() <= hi - lo)
            .ok_or_else(|| {
                format!(
                    "{name} needs a finite depth between {} and {}",
                    lo - hi,
                    hi - lo
                )
            })?;
        Ok(Self {
            parameter,
            source,
            depth,
        })
    }
}

impl TryFrom<String> for Route {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Route> for String {
    fn from(route: Route) -> Self {
        route.to_string()
    }
}

pub fn list_mods() {
    println!("--mod PARAM=SOURCE:DEPTH (repeat to combine mappings)\nSources: {}\n\nDepth is signed and uses the parameter's units. Parameter ranges:", SOURCES.join(", "));
    for (group, names) in PARAMETER_GROUPS {
        println!("  {group}");
        for name in *names {
            let (_, lo, hi) = PARAMETERS[parameter(name).unwrap()];
            println!("    {name:<18} {lo} to {hi}");
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shader: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub react: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub react_band: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub react_effect: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hue: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub white: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vignette: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(rename = "mod", skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<Route>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Preset {
    format: String,
    version: u8,
    pub settings: Settings,
    pub remembered_vignette: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_levels: BTreeMap<String, f64>,
}

impl Preset {
    pub fn from_json(text: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        if let Some(settings) = value.get("settings").and_then(serde_json::Value::as_object) {
            ensure!(
                !settings.values().any(serde_json::Value::is_null),
                "invalid null preset setting"
            );
        }
        let preset: Self = serde_json::from_value(value)?;
        ensure!(
            preset.format == "gloam-preset" && preset.version == 1,
            "expected a version 1 Gloam preset"
        );
        let s = &preset.settings;
        if let Some(shader) = s.shader.as_deref() {
            ensure!(
                !["swirl", "original-swirl"].contains(&shader),
                "the Swirl shader has been retired"
            );
            ensure!(SHADERS.contains(&shader), "unknown shader {shader:?}");
        }
        if let Some(palette) = s.palette.as_deref() {
            ensure!(
                PALETTES.iter().any(|p| p.0 == palette),
                "unknown palette {palette:?}"
            );
        }
        for (value, choices) in [
            (s.react_band.as_deref(), &BANDS[..]),
            (s.react_effect.as_deref(), &EFFECTS[..]),
        ] {
            if let Some(value) = value {
                ensure!(choices.contains(&value), "unknown reaction mode {value:?}");
            }
        }
        if let Some(background) = &s.background {
            ensure!(
                hex_colour(background).is_some(),
                "invalid background colour"
            );
        }
        ensure!(
            s.vignette.map_or(true, |w| (0.0..=1.0).contains(&w)),
            "invalid vignette width"
        );
        ensure!(
            preset
                .remembered_vignette
                .map_or(true, |w| w > 0.0 && w <= 1.0),
            "invalid saved vignette width"
        );
        if !preset.base_levels.is_empty() {
            ensure!(
                s.shader
                    .as_deref()
                    .is_some_and(|shader| shader != "default"),
                "saved base levels require a lab shader"
            );
        }
        for (name, value) in &preset.base_levels {
            let Some(index) = parameter(name) else {
                bail!("invalid saved base level for {name}")
            };
            let (_, lo, hi) = PARAMETERS[index];
            ensure!(
                (lo..=hi).contains(value),
                "base level for {name} must be between {lo} and {hi}"
            );
        }
        Ok(preset)
    }

    pub fn read(name_or_path: &str) -> Result<Self> {
        let preset = match BUNDLED.iter().find(|(name, _)| *name == name_or_path) {
            Some((_, json)) => Self::from_json(json),
            None => fs::read_to_string(expand_home(name_or_path))
                .map_err(anyhow::Error::from)
                .and_then(|json| Self::from_json(&json)),
        };
        preset.with_context(|| format!("could not load preset {name_or_path:?}"))
    }

    pub fn apply_cli(&mut self, cli: &Cli) {
        let s = &mut self.settings;
        s.shader = cli.shader.clone().or(s.shader.take());
        s.palette = cli.palette.clone().or(s.palette.take());
        s.hold = if cli.hold || cli.cycle {
            Some(cli.hold)
        } else {
            s.hold
        };
        s.react = cli.react.or(s.react);
        s.react_band = cli.react_band.clone().or(s.react_band.take());
        s.react_effect = cli.react_effect.clone().or(s.react_effect.take());
        s.speed = cli.speed.or(s.speed);
        s.hue = cli.hue.or(s.hue);
        s.brightness = cli.brightness.map(f64::from).or(s.brightness);
        s.colour = cli.colour.or(s.colour);
        s.white = cli.white.or(s.white);
        s.vignette = cli.vignette.or(s.vignette);
        s.background = cli.background.clone().or(s.background.take());
        s.routes.extend_from_slice(&cli.routes);
    }

    pub fn save(mut self, path: &str) -> Result<()> {
        self.format = "gloam-preset".into();
        self.version = 1;
        let dest = expand_home(path);
        write_new(&dest, &serde_json::to_vec_pretty(&self)?)
            .with_context(|| format!("could not save preset {path:?}"))
    }
}

fn write_new(dest: &Path, json: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let directory = dest.parent().unwrap_or_else(|| Path::new("."));
    let (temp, mut file) = loop {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = directory.join(format!(".gloam-preset-{}-{sequence}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = (|| {
        file.write_all(json)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::hard_link(&temp, dest)
    })();
    let _ = fs::remove_file(temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_round_trips_bundled_presets_without_overwriting() {
        let directory = env::temp_dir().join(format!("gloam-test-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for (name, json) in BUNDLED {
            let preset = Preset::read(name).unwrap();
            let expected = Preset::from_json(json).unwrap();
            assert_eq!(
                serde_json::to_value(&preset).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
            let path = directory.join(format!("{name} preset.json"));
            let path = path.to_str().unwrap();
            let routes = preset.settings.routes.clone();
            preset.save(path).unwrap();
            let reloaded = Preset::read(path).unwrap();
            assert_eq!(reloaded.settings.routes, routes);
            assert!(reloaded.save(path).is_err());
            assert_eq!(Preset::read(path).unwrap().settings.routes, routes);
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
