pub const SHADERS: [&str; 5] = [
    "default",
    "sphere",
    "sodium-fog",
    "aurora-curtain",
    "violet-glass",
];
pub const BANDS: [&str; 4] = ["all", "bass", "mids", "treble"];
pub const EFFECTS: [&str; 7] = [
    "all",
    "zoom",
    "colour",
    "speed",
    "phase",
    "warp",
    "band-frequency",
];
pub const SOURCES: [&str; 8] = [
    "all",
    "bass",
    "mids",
    "treble",
    "bass-hit",
    "mids-hit",
    "treble-hit",
    "beat",
];
pub const LEVELS: [(f64, &str); 9] = [
    (0.0, "off"),
    (0.5, "subtle"),
    (1.0, "gentle"),
    (1.6, "normal"),
    (2.4, "lively"),
    (3.5, "strong"),
    (5.0, "wild"),
    (7.0, "extreme"),
    (10.0, "unhinged"),
];
pub const PALETTES: [(&str, [f64; 3]); 18] = [
    ("powder", [1.4, 2.0, 4.2]),
    ("ember", [4.4, 1.2, 1.4]),
    ("periwinkle", [1.6, 3.6, 1.8]),
    ("ice", [3.2, 2.8, 4.0]),
    ("frost", [1.2, 3.8, 3.6]),
    ("orchid", [2.6, 4.4, 1.8]),
    ("lavender", [2.0, 1.4, 3.8]),
    ("wisteria", [3.4, 3.6, 1.4]),
    ("dusk", [1.8, 4.0, 2.4]),
    ("slate", [2.8, 1.2, 2.6]),
    ("copper", [4.2, 2.8, 1.2]),
    ("mist", [1.4, 2.6, 3.2]),
    ("steel", [2.4, 3.4, 4.2]),
    ("aurora", [1.2, 2.2, 4.4]),
    ("mineral", [2.2, 4.2, 2.8]),
    ("chalk", [3.0, 1.8, 4.4]),
    ("vine", [1.8, 4.0, 3.2]),
    ("moth", [3.8, 3.0, 2.2]),
];
pub const PARAMETERS: [(&str, f64, f64); 53] = [
    ("phase", -25.0, 25.0),
    ("warp-strength", 0.0, 0.6),
    ("band-frequency", 0.2, 4.0),
    ("speed", -16.0, 16.0),
    ("drive", 0.0, 1.5),
    ("warp", 0.0, 6.0),
    ("scale", 0.15, 4.0),
    ("frequency", 0.2, 14.0),
    ("origin", 0.0, 4096.0),
    ("angle", -180.0, 180.0),
    ("twist", -12.0, 12.0),
    ("offset-x", -4.0, 4.0),
    ("offset-y", -4.0, 4.0),
    ("pixel", 1.0, 90.0),
    ("mirror-x", 0.0, 1.0),
    ("mirror-y", 0.0, 1.0),
    ("short-edge", 0.0, 1.0),
    ("viewport-origin", 0.0, 1.0),
    ("centre-phase", 0.0, 1.0),
    ("epsilon", 1e-05, 0.01),
    ("light", 0.0, 2.0),
    ("curvature", 0.0, 6.0),
    ("light-frequency", 0.0, 12.0),
    ("light-divisor", 0.01, 2.0),
    ("first-lobe", 0.0, 1.0),
    ("saturation", 0.0, 3.0),
    ("exposure", 0.2, 3.0),
    ("opacity", 0.0, 1.0),
    ("invert", 0.0, 1.0),
    ("vignette", 0.0, 1.0),
    ("vignette-start", 0.0, 2.0),
    ("vignette-end", 0.01, 2.5),
    ("vignette-power", 0.1, 6.0),
    ("vignette-pre", 0.0, 1.0),
    ("palette-mix", 0.0, 1.0),
    ("bias-r", -5.0, 5.0),
    ("bias-g", -5.0, 5.0),
    ("bias-b", -5.0, 5.0),
    ("amplitude-r", 0.0, 6.0),
    ("amplitude-g", 0.0, 6.0),
    ("amplitude-b", 0.0, 6.0),
    ("wave-rate-r", 0.0, 8.0),
    ("wave-rate-g", 0.0, 8.0),
    ("wave-rate-b", 0.0, 8.0),
    ("wave-phase-r", -6.284, 6.284),
    ("wave-phase-g", -6.284, 6.284),
    ("wave-phase-b", -6.284, 6.284),
    ("carrier-rate-r", 0.0, 8.0),
    ("carrier-rate-g", 0.0, 8.0),
    ("carrier-rate-b", 0.0, 8.0),
    ("carrier-phase-r", -6.284, 6.284),
    ("carrier-phase-g", -6.284, 6.284),
    ("carrier-phase-b", -6.284, 6.284),
];
pub const PARAMETER_GROUPS: &[(&str, &[&str])] = &[
    (
        "Motion",
        &["speed", "phase", "drive", "warp", "warp-strength"],
    ),
    (
        "Geometry",
        &[
            "scale",
            "frequency",
            "band-frequency",
            "origin",
            "angle",
            "twist",
            "offset-x",
            "offset-y",
            "pixel",
            "mirror-x",
            "mirror-y",
            "short-edge",
            "viewport-origin",
            "centre-phase",
            "epsilon",
        ],
    ),
    (
        "Lighting",
        &[
            "light",
            "curvature",
            "light-frequency",
            "light-divisor",
            "first-lobe",
        ],
    ),
    (
        "Image",
        &[
            "saturation",
            "exposure",
            "opacity",
            "invert",
            "vignette",
            "vignette-start",
            "vignette-end",
            "vignette-power",
            "vignette-pre",
            "palette-mix",
        ],
    ),
    (
        "RGB waves",
        &[
            "bias-r",
            "bias-g",
            "bias-b",
            "amplitude-r",
            "amplitude-g",
            "amplitude-b",
            "wave-rate-r",
            "wave-rate-g",
            "wave-rate-b",
            "wave-phase-r",
            "wave-phase-g",
            "wave-phase-b",
            "carrier-rate-r",
            "carrier-rate-g",
            "carrier-rate-b",
            "carrier-phase-r",
            "carrier-phase-g",
            "carrier-phase-b",
        ],
    ),
];
pub const LAB_BASES: [[f64; PARAMETERS.len()]; 4] = [
    [
        -0.246,
        0.0,
        1.0,
        3.145,
        0.0,
        0.2,
        1.0,
        2.65,
        84.0,
        45.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        1.0,
        0.0,
        1.0,
        0.00012,
        0.4,
        0.369,
        6.5,
        0.5155013718214642,
        1.0,
        1.0,
        1.0,
        1.0,
        0.0,
        1.0,
        0.64,
        0.96,
        1.9,
        1.0,
        0.0,
        0.01026,
        -0.59235,
        -2.77802,
        1.42132,
        1.43719,
        1.43851,
        0.0,
        0.0,
        0.0,
        1.5707963267948966,
        1.5707963267948966,
        1.5707963267948966,
        1.0,
        1.0,
        1.0,
        0.41413,
        2.941236326794897,
        2.25187,
    ],
    [
        -4.79465, 0.0, 1.0, 0.28, 0.19, 0.87, 0.96, 2.1, 7.9, -104.0, 0.65, 0.0, 0.0, 1.0, 0.0,
        0.0, 1.0, 0.0, 1.0, 0.00012, 0.82, 0.0, 0.9981, 0.833, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.15,
        1.15, 1.0, 0.0, 0.0, -1.0, -1.82, -4.02, 0.85, 0.53, 0.37, 0.51, 0.51, 0.48, 0.42, 0.15,
        -0.34, 2.04, 2.04, 1.92, 0.0, 1.5708, 0.0,
    ],
    [
        -15.01939, 0.0, 1.0, 0.42, 0.18, 0.92, 0.9, 2.62, 18.0, -88.0, 0.16, 0.0, 0.0, 1.0, 0.0,
        0.0, 1.0, 0.0, 1.0, 0.00012, 0.86, 0.0, 0.9981, 0.833, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.62,
        1.25, 1.0, 0.0, 0.0, -1.26, -1.69, -3.88, 0.35, 0.91, 0.75, 0.56, 0.5, 0.51, 0.3, 0.5, 0.5,
        2.42, 2.28, 2.1, 0.5, 1.5708, 1.16,
    ],
    [
        1.7, 0.0, 1.0, -0.3, 0.29, 0.9, 1.0, 2.1, 3.9, 17.0, -0.94, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
        0.0, 1.0, 0.00012, 0.86, 0.0, 0.9981, 0.833, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.15, 1.15, 1.0,
        0.0, 0.0, -1.01, -1.65, -3.66, 0.68, 0.48, 0.56, 0.7, 0.65, 0.63, 0.49, 0.16, 0.31, 1.41,
        1.41, 1.41, 0.31, 2.06, 0.3,
    ],
];
pub const HELP: &[&str] = &[
    "Right / Left: next / previous bundled preset",
    "g / G: next / previous shader",
    "p / P: next / previous palette",
    "h: hold palette / resume automatic changes",
    "v: toggle vignette",
    "( / ): narrower / wider vignette",
    "[ / ]: darker / brighter",
    "+ / -: rotate hue forward / backward",
    "< / > or , / .: slower / faster colours",
    "r / R: react more / less",
    "a / A: change reaction band or selected mapping source",
    "e / E: cycle reaction effects",
    "u: edit custom audio mappings on lab shaders",
    "w: name and save the current preset",
    "l: load a preset by path",
    "Up / Down or 0 / 9: louder / quieter",
    "m: mute / unmute",
    "{ / }: picture earlier / later by 10 ms",
    "n / b: next / previous source",
    "t: show / hide now playing",
    "i: show audio output information",
    "s: toggle current settings",
    "?: toggle help",
    "Right, Space or f: next page",
    "Left or b: previous page",
    "q / x: close pager",
    "q: quit from the visualiser",
];

// Indices into the parameter and preset tables above.
pub const PHASE: usize = 0;
pub const WARP_STRENGTH: usize = 1;
pub const BAND_FREQUENCY: usize = 2;
pub const SPEED: usize = 3;
pub const DRIVE: usize = 4;
pub const WARP: usize = 5;
pub const SCALE: usize = 6;
pub const FREQUENCY: usize = 7;
pub const ORIGIN: usize = 8;
pub const ANGLE: usize = 9;
pub const TWIST: usize = 10;
pub const OFFSET_X: usize = 11;
pub const OFFSET_Y: usize = 12;
pub const PIXEL: usize = 13;
pub const MIRROR_X: usize = 14;
pub const MIRROR_Y: usize = 15;
pub const SHORT_EDGE: usize = 16;
pub const VIEWPORT_ORIGIN: usize = 17;
pub const CENTRE_PHASE: usize = 18;
pub const EPSILON: usize = 19;
pub const LIGHT: usize = 20;
pub const CURVATURE: usize = 21;
pub const LIGHT_FREQUENCY: usize = 22;
pub const LIGHT_DIVISOR: usize = 23;
pub const FIRST_LOBE: usize = 24;
pub const SATURATION: usize = 25;
pub const EXPOSURE: usize = 26;
pub const OPACITY: usize = 27;
pub const INVERT: usize = 28;
pub const VIGNETTE: usize = 29;
pub const VIGNETTE_START: usize = 30;
pub const VIGNETTE_END: usize = 31;
pub const VIGNETTE_POWER: usize = 32;
pub const VIGNETTE_PRE: usize = 33;
pub const PALETTE_MIX: usize = 34;
pub const BIAS_R: usize = 35;
pub const AMPLITUDE_R: usize = 38;
pub const WAVE_RATE_R: usize = 41;
pub const WAVE_PHASE_R: usize = 44;
pub const CARRIER_RATE_R: usize = 47;
pub const CARRIER_PHASE_R: usize = 50;
