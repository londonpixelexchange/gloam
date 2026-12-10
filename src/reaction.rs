use crate::{
    audio::{FFT, RATE},
    config::Route,
    data::*,
    shader::{Shape, Values, PARAM_COUNT},
};
use std::{f64::consts::TAU, ops::Range};

const COUNT: usize = 24;
const BAND_RANGES: [Range<usize>; 4] = [0..COUNT, 0..6, 6..15, 15..COUNT];

pub struct Analyser {
    window: [f64; FFT],
    spectrum: [(f64, f64); FFT],
    reverse: [usize; FFT],
    roots: [(f64, f64); FFT / 2],
    bins: [Range<usize>; COUNT],
    peak: [f64; COUNT],
    bands: [f64; COUNT],
    target: [f64; COUNT],
    flux: [f64; COUNT],
    loud_peak: f64,
    loud: f64,
    bass_avg: f64,
    prev_bass: f64,
    last_beat: f64,
    beat: bool,
}

impl Default for Analyser {
    fn default() -> Self {
        let step = RATE as f64 / FFT as f64;
        let bins = std::array::from_fn(|i| {
            let edge = |i| 40.0 * (16000.0_f64 / 40.0).powf(i as f64 / COUNT as f64);
            let (lo, hi) = (edge(i), edge(i + 1));
            let start = (lo / step).ceil() as usize;
            let end = (hi / step).ceil() as usize;
            if end > start {
                start..end
            } else {
                let centre = ((lo + hi) / (2.0 * step)).round() as usize;
                centre..centre + 1
            }
        });
        Self {
            window: std::array::from_fn(|i| {
                (1.0 - (TAU * i as f64 / (FFT - 1) as f64).cos()) * 0.5
            }),
            spectrum: [(0.0, 0.0); FFT],
            reverse: std::array::from_fn(|i: usize| {
                i.reverse_bits() >> (usize::BITS - FFT.ilog2())
            }),
            roots: std::array::from_fn(|i| {
                let (sin, cos) = (-TAU * i as f64 / FFT as f64).sin_cos();
                (cos, sin)
            }),
            bins,
            peak: [1.0; COUNT],
            bands: [0.0; COUNT],
            target: [0.0; COUNT],
            flux: [0.0; COUNT],
            loud_peak: 0.02,
            loud: 0.0,
            bass_avg: 0.0,
            prev_bass: 0.0,
            last_beat: -1.0,
            beat: false,
        }
    }
}

impl Analyser {
    pub fn update(&mut self, samples: &[f64; FFT], dt: f64, now: f64) {
        if samples.iter().any(|sample| *sample != 0.0) {
            for (i, sample) in samples.iter().enumerate() {
                self.spectrum[self.reverse[i]] = (sample * self.window[i], 0.0);
            }
            // Radix-2 FFT with precomputed bit reversal and unit roots.
            for log in 1..=FFT.ilog2() {
                let span = 1 << log;
                let half = span / 2;
                for group in self.spectrum.chunks_exact_mut(span) {
                    let (left, right) = group.split_at_mut(half);
                    for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                        let (cos, sin) = self.roots[i * FFT / span];
                        let (re, im) = (cos * b.0 - sin * b.1, sin * b.0 + cos * b.1);
                        *b = (a.0 - re, a.1 - im);
                        *a = (a.0 + re, a.1 + im);
                    }
                }
            }
        } else {
            self.spectrum.fill((0.0, 0.0));
        }
        let raw: [f64; COUNT] = std::array::from_fn(|i| {
            let bins = &self.spectrum[self.bins[i].clone()];
            bins.iter().map(|(re, im)| re.hypot(*im)).sum::<f64>() / bins.len() as f64
        });
        let floor = 0.2_f64.max(0.004 * maximum(&self.peak));
        let peak_decay = (-dt / 6.0).exp();
        let band_decay = (-dt / 0.25).exp();
        for (i, raw) in raw.iter().copied().enumerate() {
            self.peak[i] = (self.peak[i] * peak_decay).max(raw).max(floor);
            let target = (raw / self.peak[i]).clamp(0.0, 1.0).powf(1.5);
            self.flux[i] = (target - self.target[i]).max(0.0);
            self.target[i] = target;
            self.bands[i] = target.max(self.bands[i] * band_decay);
        }
        let rms = (samples.iter().map(|x| x * x).sum::<f64>() / FFT as f64).sqrt();
        self.loud_peak = (self.loud_peak * (-dt / 10.0).exp()).max(rms).max(0.02);
        self.loud = (rms / self.loud_peak).min(1.0).powf(1.5);
        let bass = raw[..4].iter().sum::<f64>();
        self.beat = bass > self.bass_avg * 1.5
            && bass > self.prev_bass
            && mean(&self.bands[..4]) > 0.3
            && now - self.last_beat > 0.28;
        if self.beat {
            self.last_beat = now;
        }
        self.bass_avg += (bass - self.bass_avg) * (dt / 0.8).min(1.0);
        self.prev_bass = bass;
    }

    pub fn input(&self, source: usize) -> f64 {
        match source {
            0 => self.loud,
            7 => f64::from(u8::from(self.beat)),
            1..=3 => maximum(&self.bands[BAND_RANGES[source].clone()]),
            _ => maximum(&self.flux[BAND_RANGES[source - 3].clone()]),
        }
    }
}

pub fn ease(value: f64, target: f64, dt: f64, tau: f64) -> f64 {
    value + (target - value) * (1.0 - (-dt / tau).exp())
}

fn follow(value: f64, target: f64, dt: f64, rise: f64, fall: f64) -> f64 {
    ease(value, target, dt, if target > value { rise } else { fall })
}

fn maximum(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0, f64::max)
}
fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

pub fn builtin_routes(shader: usize, band: usize, effect: usize) -> Vec<Route> {
    let route = |parameter, source, depth| Route {
        parameter,
        source,
        depth,
    };
    if shader == 1 && effect == 0 {
        let chosen = |default| {
            if band == 0 {
                default
            } else {
                band + if default >= 4 { 3 } else { 0 }
            }
        };
        return vec![
            route(FREQUENCY, chosen(4), 2.25),
            route(SPEED, chosen(4), -2.2),
            route(PHASE, chosen(2), -1.8),
            route(ANGLE, chosen(3), 34.0),
            route(CARRIER_RATE_R + 2, chosen(6), 0.62),
        ];
    }
    if (4..=6).contains(&effect) {
        return vec![route(effect - 4, band, [1.8, 0.18, 0.85][effect - 4])];
    }
    Vec::new()
}

struct Spring {
    x: f64,
    v: f64,
    w: f64,
}

impl Spring {
    fn new(hz: f64) -> Self {
        Self {
            x: 0.0,
            v: 0.0,
            w: TAU * hz,
        }
    }

    fn update(&mut self, target: f64, impulse: f64, dt: f64) -> f64 {
        self.v += impulse;
        let steps = (dt / 0.01) as usize + 1;
        let h = dt / steps as f64;
        for _ in 0..steps {
            self.v += (self.w * self.w * (target - self.x) - 0.7 * self.w * self.v) * h;
            self.x += self.v * h;
        }
        self.x
    }
}

pub struct Reactor {
    levels: [f64; 8],
    peaks: [f64; 8],
    spectrum: [f64; 3],
    bands: [f64; COUNT],
    loud: f64,
    pace: f64,
    springs: [Spring; 5],
    drift: [f64; 5],
}

impl Default for Reactor {
    fn default() -> Self {
        Self {
            levels: [0.0; 8],
            peaks: [0.0; 8],
            spectrum: [0.0; 3],
            bands: [0.0; COUNT],
            loud: 0.0,
            pace: 1.0,
            springs: [3.5, 2.4, 3.0, 3.0, 3.0].map(Spring::new),
            drift: [0.0; 5],
        }
    }
}

pub struct Reaction {
    pub offsets: Values,
    pub pace: f64,
    pub shape: Option<Shape>,
    pub gain: [f64; 3],
}

impl Default for Reaction {
    fn default() -> Self {
        Self {
            offsets: [0.0; PARAM_COUNT],
            pace: 1.0,
            shape: None,
            gain: [1.0; 3],
        }
    }
}

pub struct Input<'a> {
    pub dt: f64,
    pub shader: usize,
    pub band: usize,
    pub effect: usize,
    pub amount: f64,
    pub custom: &'a [Route],
    pub builtin: &'a [Route],
}

impl Reactor {
    pub fn update(&mut self, an: &Analyser, input: Input<'_>) -> Reaction {
        let Input {
            dt,
            shader,
            band,
            effect,
            amount,
            custom,
            builtin,
        } = input;
        let mut reaction = Reaction::default();
        let routes = if shader > 0 && !custom.is_empty() {
            custom
        } else {
            builtin
        };
        if !routes.is_empty() {
            let attack = if custom.is_empty() && effect >= 4 {
                0.09
            } else {
                0.035
            };
            for source in 0..SOURCES.len() {
                let mut target = an.input(source);
                if source >= 4 {
                    target = target.max(self.peaks[source] * (-dt / 0.065).exp());
                    self.peaks[source] = target;
                }
                self.levels[source] = follow(
                    self.levels[source],
                    target,
                    dt,
                    if source >= 4 { 0.065 } else { attack },
                    0.22,
                );
            }
            for route in routes {
                reaction.offsets[route.parameter] +=
                    route.depth * self.levels[route.source] * amount / 1.6;
            }
            return reaction;
        }
        if effect == 2 {
            if amount > 0.0 {
                for (i, level) in self.spectrum.iter_mut().enumerate() {
                    let target = if band == 0 || band == i + 1 {
                        an.input(i + 1)
                    } else {
                        0.0
                    };
                    *level = follow(*level, target, dt, 0.09, 0.28);
                    reaction.gain[i] += *level * (0.75 * amount / 1.6).min(1.25);
                }
            }
            return reaction;
        }
        for (level, target) in self.bands.iter_mut().zip(an.bands) {
            *level = follow(*level, target, dt, 0.03, 0.18);
        }
        let selected = BAND_RANGES[band].clone();
        let loud = if band == 0 {
            an.loud
        } else {
            maximum(&self.bands[selected.clone()])
        };
        self.loud = follow(self.loud, loud, dt, 0.05, 0.4);
        if amount == 0.0 {
            self.pace = ease(self.pace, 1.0, dt, 0.5);
            reaction.pace = self.pace;
            return reaction;
        }
        self.pace = ease(self.pace, 0.6 + 0.9 * amount.min(2.5) * self.loud, dt, 0.3);
        reaction.pace = self.pace;
        let kick = if an.beat && band <= 1 { 3.5 } else { 0.0 };
        let mut sway = [0.0; 5];
        for (i, range) in [0..4, 4..15, 0..6, 6..15, 15..24].into_iter().enumerate() {
            let (level, flux) = if band == 0 {
                (mean(&self.bands[range.clone()]), mean(&an.flux[range]))
            } else {
                (loud, maximum(&an.flux[selected.clone()]))
            };
            let impulse =
                amount * ([7.0, 4.0, 8.0, 8.0, 8.0][i] * flux + if i == 0 { kick } else { 0.0 });
            let x = self.springs[i].update(
                if i < 2 { 0.3 } else { 0.25 } * amount * level,
                impulse,
                dt,
            );
            self.drift[i] = ease(self.drift[i], x, dt, 2.5);
            sway[i] = x - self.drift[i];
        }
        let limit = 0.5 + 0.12 * amount;
        let squash = |n: f64, cap: f64| cap * (n / cap).tanh();
        let size = squash(sway[0], 1.5 * limit).exp();
        match effect {
            0 if shader >= 2 => reaction.pace = 1.0 + 0.3 * (self.pace - 1.0),
            0 => {
                reaction.shape = Some(Shape {
                    size,
                    squash: squash(sway[1], limit),
                    channels: std::array::from_fn(|i| squash(sway[i + 2], limit).exp()),
                })
            }
            1 => {
                reaction.pace = 1.0;
                reaction.shape = Some(Shape {
                    size,
                    ..Shape::default()
                });
            }
            _ => {}
        }
        reaction
    }
}
