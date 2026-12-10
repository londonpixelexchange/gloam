use crate::data::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub const PARAM_COUNT: usize = PARAMETERS.len();
pub const DEFAULT_RATE: f64 = 4.0 * PI / 210.0 * 8.0;
pub type Values = [f64; PARAM_COUNT];
pub type WavePhases = [[f64; 3]; 2];
const SMALL: f64 = 0.00012;
type Rgb = [f64; 3];

#[derive(Clone, Copy)]
pub struct Shape {
    pub size: f64,
    pub squash: f64,
    pub channels: Rgb,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            size: 1.0,
            squash: 0.0,
            channels: [1.0; 3],
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Pixel {
    pub rgb: [u8; 3],
    pub phase: u8,
}

pub fn mix(a: f64, b: f64, weight: f64) -> f64 {
    a + (b - a) * weight
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub fn default_vignette(shader: usize) -> f64 {
    if matches!(shader, 1 | 3) {
        let p = LAB_BASES[shader - 1];
        1.0 - p[VIGNETTE_START] / p[VIGNETTE_END]
    } else {
        0.0
    }
}

pub fn base_values(shader: usize, saturation: Option<f64>, vignette: f64) -> Values {
    if shader == 0 {
        let mut values = [0.0; PARAM_COUNT];
        values[SPEED] = DEFAULT_RATE;
        values[BAND_FREQUENCY] = 1.0;
        values[SATURATION] = saturation.unwrap_or(0.5);
        return values;
    }
    let mut values = LAB_BASES[shader - 1];
    values[SATURATION] = saturation.unwrap_or(values[SATURATION]);
    if default_vignette(shader) > 0.0 && vignette > 0.0 {
        values[VIGNETTE_START] = (1.0 - vignette) * values[VIGNETTE_END];
    } else {
        values[VIGNETTE] = 0.0;
    }
    values
}

pub fn values_with_offsets(base: &Values, offsets: &Values) -> Values {
    std::array::from_fn(|index| {
        let (_, lo, hi) = PARAMETERS[index];
        if offsets[index] == 0.0 {
            base[index]
        } else {
            (base[index] + offsets[index]).clamp(lo, hi)
        }
    })
}

fn warp(x: f64, y: f64, t: f64, strength: f64, stretch: bool) -> (f64, f64) {
    let t = t * 0.7;
    let angle = y.atan2(x);
    let radius = x.hypot(y);
    let wx = (y * 3.0 + t * 1.7).sin() * (angle * 2.0 + t).cos()
        + 0.5 * (radius * 5.0 - t * 0.9).sin()
        + 0.3 * (y * 7.0 + t * 2.3).cos();
    let wy = (x * 4.0 - t * 1.3).cos() * (angle * 3.0 - t * 0.7).sin()
        + 0.6 * (radius * 3.0 + t * 1.1).cos()
        + 0.4 * (x * 6.0 - t * 1.9).sin();
    let scale = if stretch { 1.0 + 2.0 * strength } else { 1.0 };
    (
        (x + 1.2 * strength * wx) * scale,
        (y + 1.2 * strength * wy) * scale,
    )
}

fn darkening(radius: f64) -> f64 {
    let d = 0.4 / radius.sin().cos();
    ((d * 0.9981 + SMALL * 0.5).sin() / 0.833).powi(2)
}

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub shader: usize,
    pub values: &'a Values,
    pub time: f64,
    pub palette: usize,
    pub next: Option<(usize, f64)>,
    pub hue: f64,
    pub brightness: f64,
    pub keep_hue: f64,
    pub vignette: f64,
    pub background: [u8; 3],
    pub shape: Option<Shape>,
    pub gain: Rgb,
    pub wave_phases: WavePhases,
}

pub struct Grid {
    pub width: usize,
    pub height: usize,
    cw: usize,
    ch: usize,
    physical_width: f64,
    physical_height: f64,
    origin: (f64, f64),
    points: Vec<Point>,
    dark_min: f64,
    dark_span: f64,
}

struct Point {
    col: usize,
    row: usize,
    x: f64,
    y: f64,
    radius: f64,
    dark: f64,
    phase: f64,
}

impl Grid {
    pub fn new(cols: usize, rows: usize, cw: usize, ch: usize) -> Self {
        let width = (cols / cw).max(1);
        let height = ((rows - 1) * 2 / ch).max(1);
        let physical_width = (width * cw) as f64;
        let physical_height = (height * ch) as f64;
        let aspect = physical_height / physical_width;
        let origin_x = 0.1 / SMALL / 250.0 / 512.0 * 1600.0;
        let origin = (origin_x, origin_x * aspect);
        let mut dark_min: f64 = 1.0;
        let mut dark_max: f64 = 0.0;
        let mut points = Vec::with_capacity(width * height);
        for row in 0..height {
            let y = ((height as f64 - row as f64 - 0.5) * 2.0 / height as f64 - 1.0) * aspect;
            for col in 0..width {
                let x = (col as f64 + 0.5) * 2.0 / width as f64 - 1.0;
                let radius = x.hypot(y);
                let dark = darkening(radius);
                dark_min = dark_min.min(dark);
                dark_max = dark_max.max(dark);
                points.push(Point {
                    col,
                    row,
                    x,
                    y,
                    radius,
                    dark,
                    phase: (x + origin.0).hypot(y + origin.1) + SMALL.sin(),
                });
            }
        }
        let dark_span = if dark_max == dark_min {
            1.0
        } else {
            dark_max - dark_min
        };
        Self {
            width,
            height,
            cw,
            ch,
            physical_width,
            physical_height,
            origin,
            points,
            dark_min,
            dark_span,
        }
    }

    pub fn paint(&self, frame: Frame<'_>, pixels: &mut Vec<Pixel>) {
        pixels.clear();
        let hue = (frame.hue != 0.0).then(|| hue_matrix(frame.hue));
        let radial = default_vignette(frame.shader) > 0.0;
        let lab = (frame.shader != 0).then(|| LabPass::new(self, &frame));
        for point in &self.points {
            let (mut rgb, phase, edge) = match &lab {
                Some(lab) => lab.shade(point, &frame, self),
                None => self.original(point, &frame),
            };
            if let Some(matrix) = hue {
                rgb = matrix.map(|row| dot(rgb, row));
            }
            for (i, value) in rgb.iter_mut().enumerate() {
                *value =
                    (*value * frame.gain[i] * (255.0 * frame.brightness / 100.0)).clamp(0.0, 255.0);
            }
            if let Some(edge) = edge {
                let coverage = edge.max(rgb.into_iter().fold(0.0, f64::max) / 255.0);
                for (value, bg) in rgb.iter_mut().zip(frame.background) {
                    *value += f64::from(bg) * (1.0 - coverage);
                }
            }
            if !radial && frame.vignette > 0.0 {
                let edge = |pos: usize, count: usize| {
                    let p = if count > 1 {
                        2.0 * pos as f64 / (count - 1) as f64 - 1.0
                    } else {
                        0.0
                    };
                    smooth((1.0 - p.abs()) / frame.vignette)
                };
                let alpha = edge(point.col, self.width) * edge(point.row, self.height);
                for (value, bg) in rgb.iter_mut().zip(frame.background) {
                    *value = mix(f64::from(bg), *value, alpha);
                }
            }
            pixels.push(Pixel {
                rgb: rgb.map(|v| v.round().clamp(0.0, 255.0) as u8),
                phase,
            });
        }
    }

    fn original(&self, point: &Point, frame: &Frame<'_>) -> (Rgb, u8, Option<f64>) {
        let p = frame.values;
        let mut phase = point.phase;
        if p[WARP_STRENGTH] != 0.0 {
            let (x, y) = warp(point.x, point.y, frame.time, p[WARP_STRENGTH], false);
            phase = (x + self.origin.0).hypot(y + self.origin.1) + SMALL.sin();
        }
        phase +=
            (phase - self.origin.0.hypot(self.origin.1) - SMALL.sin()) * (p[BAND_FREQUENCY] - 1.0);
        phase += p[PHASE] + frame.time;
        let dark = match frame.shape {
            None => [point.dark; 3],
            Some(s) => {
                let r = point.radius
                    / (s.size * (s.squash * (2.0 * point.y.atan2(point.x)).cos()).exp());
                s.channels.map(|k| darkening(r / k))
            }
        };
        let shade = |palette: usize| {
            let wave = [
                (3.2 + phase).sin() * (phase * 1.5).cos(),
                (2.5 + phase).sin() * (phase * 1.5).sin(),
                (2.5 + phase).sin() * (phase * 3.5).cos(),
            ];
            let rgb = highlights(
                std::array::from_fn(|i| (PALETTES[palette].1[i] + wave[i]) * dark[i]),
                frame.keep_hue,
            );
            let y = dot(rgb, [0.2126, 0.7152, 0.0722]);
            rgb.map(|v| 0.9 * mix(y, v, p[SATURATION]).clamp(0.0, 1.0) + 0.0102)
        };
        let mut rgb = shade(frame.palette);
        if let Some((index, sweep)) = frame.next {
            let mid = (point.dark - self.dark_min) / self.dark_span;
            let weight = ((sweep * 1.25 - mid) / 0.25).clamp(0.0, 1.0);
            let next = shade(index);
            rgb = std::array::from_fn(|i| mix(rgb[i], next[i], weight));
        }
        (
            rgb,
            ((phase.rem_euclid(2.0 * TAU) / (2.0 * TAU)) * 100.0) as u8,
            None,
        )
    }
}

struct LabPass {
    origin: (f64, f64),
    phase_offset: f64,
    spacing: f64,
    warped_origin_distance: f64,
    angle_reference: [Rgb; 2],
    palette: Rgb,
    reference: f64,
    strength: f64,
    shape: Shape,
    shape_scale: f64,
    shape_aspect: f64,
}

impl LabPass {
    fn new(grid: &Grid, frame: &Frame<'_>) -> Self {
        let p = frame.values;
        let (sin, cos) = p[ANGLE].to_radians().sin_cos();
        let viewport = p[VIEWPORT_ORIGIN] * 0.1 / p[EPSILON] / 250.0 / 512.0 * 8.0;
        let origin = (
            p[ORIGIN] * cos + viewport * grid.physical_width,
            p[ORIGIN] * sin + viewport * grid.physical_height,
        );
        let strength = p[DRIVE] * p[WARP];
        let warped_origin = if strength != 0.0 {
            warp(origin.0, origin.1, frame.time, strength, true)
        } else {
            origin
        };
        let lab = &LAB_BASES[frame.shader - 1];
        let anchor = frame.time + lab[ORIGIN] * lab[FREQUENCY] * (1.0 - lab[CENTRE_PHASE]);
        let angle_reference = [WAVE_RATE_R, CARRIER_RATE_R].map(|start| {
            std::array::from_fn(|i| {
                frame.wave_phases[usize::from(start == CARRIER_RATE_R)][i]
                    - anchor * (p[start + i] - lab[start + i])
            })
        });
        let colours = |index: usize| {
            let next = (index + 1) % PALETTES.len();
            std::array::from_fn::<_, 3, _>(|i| {
                mix(PALETTES[index].1[i], PALETTES[next].1[i], p[PALETTE_MIX])
            })
        };
        let mut palette = colours(frame.palette);
        if let Some((next, sweep)) = frame.next {
            let next = colours(next);
            palette = std::array::from_fn(|i| mix(palette[i], next[i], smooth(sweep)));
        }
        let shape = frame.shape.unwrap_or_default();
        Self {
            origin,
            phase_offset: p[EPSILON].sin() + p[PHASE] - p[ORIGIN] * p[FREQUENCY] * p[CENTRE_PHASE]
                + frame.time,
            spacing: (p[BAND_FREQUENCY] - 1.0) * p[FREQUENCY],
            warped_origin_distance: warped_origin.0.hypot(warped_origin.1),
            angle_reference,
            palette,
            reference: mix(
                grid.physical_width,
                grid.physical_width.min(grid.physical_height),
                p[SHORT_EDGE],
            ),
            strength,
            shape,
            shape_scale: shape.size.powf(0.25),
            shape_aspect: (0.22 * shape.squash).exp(),
        }
    }

    fn shade(&self, point: &Point, frame: &Frame<'_>, grid: &Grid) -> (Rgb, u8, Option<f64>) {
        let p = frame.values;
        let snap = |pos: f64| {
            if p[PIXEL] <= 1.0 {
                pos
            } else {
                let step = p[PIXEL] / 8.0;
                ((pos / step).floor() + 0.5) * step
            }
        };
        let x = (2.0 * snap((point.col as f64 + 0.5) * grid.cw as f64) - grid.physical_width)
            / self.reference;
        let y = (2.0 * snap((grid.height as f64 - point.row as f64 - 0.5) * grid.ch as f64)
            - grid.physical_height)
            / self.reference;
        let mut x = (mix(x, x.abs(), p[MIRROR_X]) / p[SCALE] + p[OFFSET_X])
            / (self.shape_scale * self.shape_aspect);
        let mut y = (mix(y, y.abs(), p[MIRROR_Y]) / p[SCALE] + p[OFFSET_Y]) * self.shape_aspect
            / self.shape_scale;
        let radius = x.hypot(y);
        if p[TWIST] != 0.0 {
            let (sin, cos) = (p[TWIST] * radius).sin_cos();
            (x, y) = (cos * x - sin * y, sin * x + cos * y);
        }
        if p[WARP_STRENGTH] != 0.0 {
            (x, y) = warp(x, y, frame.time, p[WARP_STRENGTH], false);
        }
        (x, y) = (x + self.origin.0, y + self.origin.1);
        if self.strength != 0.0 {
            (x, y) = warp(x, y, frame.time, self.strength, true);
        }
        let distance = x.hypot(y);
        let phase = distance * p[FREQUENCY]
            + self.phase_offset
            + (distance - self.warped_origin_distance) * self.spacing;
        let radial = radius * p[CURVATURE];
        let radial = mix(radial, radial.min(FRAC_PI_2), p[FIRST_LOBE]);
        let light_phase = p[LIGHT] * p[LIGHT_FREQUENCY] / radial.sin().cos() + p[EPSILON] * 0.5;
        let mut light =
            mix(light_phase, light_phase.min(PI), p[FIRST_LOBE]).sin() / p[LIGHT_DIVISOR];
        let edge = (p[VIGNETTE] > 0.0).then(|| {
            let outer = p[VIGNETTE_END].max(p[VIGNETTE_START] + 0.001);
            let ramp = smooth(1.0 + (radius - outer) / (outer - p[VIGNETTE_START]));
            mix(1.0, (1.0 - ramp).powf(p[VIGNETTE_POWER]), p[VIGNETTE])
        });
        if let Some(edge) = edge {
            light *= edge.powf(p[VIGNETTE_PRE]);
        }
        let rgb = highlights(
            std::array::from_fn(|i| {
                let channel_phase = phase + 1.1 * self.shape.channels[i].ln();
                let wave = (p[WAVE_PHASE_R + i]
                    + channel_phase * p[WAVE_RATE_R + i]
                    + self.angle_reference[0][i])
                    .sin();
                let carrier = (p[CARRIER_PHASE_R + i] - if i == 1 { FRAC_PI_2 } else { 0.0 }
                    + channel_phase * p[CARRIER_RATE_R + i]
                    + self.angle_reference[1][i])
                    .cos();
                (self.palette[i] + p[BIAS_R + i] + p[AMPLITUDE_R + i] * wave * carrier) * light
            }),
            frame.keep_hue,
        );
        let y = dot(rgb, [0.213, 0.715, 0.072]);
        let alpha = p[OPACITY] * edge.map_or(1.0, |edge| edge.powf(1.0 - p[VIGNETTE_PRE]));
        let rgb = rgb.map(|v| {
            let v = (mix(y, v, p[SATURATION]) * p[EXPOSURE]).clamp(0.0, 1.0);
            mix(v, 1.0 - v, p[INVERT]) * alpha
        });
        (rgb, (phase.rem_euclid(TAU) / TAU * 100.0) as u8, edge)
    }
}

fn highlights(rgb: Rgb, keep: f64) -> Rgb {
    let max = rgb.into_iter().fold(1.0, f64::max);
    rgb.map(|v| mix(v.clamp(0.0, 1.0), (v / max).clamp(0.0, 1.0), keep))
}

fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn hue_matrix(degrees: f64) -> [Rgb; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [
        [
            0.213 + c * 0.787 - s * 0.213,
            0.715 - c * 0.715 - s * 0.715,
            0.072 - c * 0.072 + s * 0.928,
        ],
        [
            0.213 - c * 0.213 + s * 0.143,
            0.715 + c * 0.285 + s * 0.140,
            0.072 - c * 0.072 - s * 0.283,
        ],
        [
            0.213 - c * 0.213 - s * 0.787,
            0.715 - c * 0.715 + s * 0.715,
            0.072 + c * 0.928 + s * 0.072,
        ],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_python_shaders() {
        // Pixels sampled from the Python renderer at the same time, palette and hue.
        let reference = [
            [
                ([17, 34, 51], 17),
                ([82, 78, 107], 15),
                ([129, 117, 175], 18),
                ([126, 129, 186], 20),
                ([76, 91, 115], 19),
            ],
            [
                ([17, 34, 51], 5),
                ([51, 64, 58], 92),
                ([204, 208, 0], 10),
                ([242, 22, 0], 22),
                ([17, 34, 51], 16),
            ],
            [
                ([139, 78, 86], 58),
                ([81, 43, 15], 36),
                ([17, 0, 33], 16),
                ([156, 76, 2], 3),
                ([50, 21, 33], 14),
            ],
            [
                ([17, 34, 51], 90),
                ([9, 18, 27], 19),
                ([0, 0, 0], 21),
                ([0, 0, 0], 22),
                ([26, 26, 59], 27),
            ],
            [
                ([161, 62, 73], 43),
                ([107, 63, 125], 20),
                ([244, 178, 238], 5),
                ([96, 50, 108], 21),
                ([172, 125, 196], 13),
            ],
        ];
        let points = [(0, 0), (1, 3), (5, 4), (6, 3), (9, 7)];
        let grid = Grid::new(11, 6, 1, 1);
        let mut pixels = Vec::new();
        for (shader, expected) in reference.into_iter().enumerate() {
            let vignette = if shader == 0 {
                0.45
            } else {
                default_vignette(shader)
            };
            let values = base_values(shader, None, vignette);
            grid.paint(
                Frame {
                    shader,
                    values: &values,
                    time: 0.731,
                    palette: 0,
                    next: None,
                    hue: 15.0,
                    brightness: 100.0,
                    keep_hue: if shader == 0 { 0.5 } else { 0.0 },
                    vignette,
                    background: [17, 34, 51],
                    shape: None,
                    gain: [1.0; 3],
                    wave_phases: [[0.0; 3]; 2],
                },
                &mut pixels,
            );
            for ((x, y), (rgb, phase)) in points.into_iter().zip(expected) {
                let pixel = pixels[y * grid.width + x];
                assert_eq!(
                    (pixel.rgb, pixel.phase),
                    (rgb, phase),
                    "{} ({x}, {y})",
                    SHADERS[shader]
                );
            }
        }
    }
}
