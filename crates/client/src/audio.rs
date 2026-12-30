//! All sound is synthesised here at startup: short one-shots plus three loops
//! whose volume and pitch follow the player's speed.

use crate::settings::Settings;
use crate::player::Player;
use crate::trials::{Cue, Trials};
use bevy::audio::{AddAudioSource, AudioSinkPlayback, ChannelCount, Decodable, PlaybackMode, SampleRate, Source, Volume};
use bevy::prelude::*;
use shared::movement::*;
use shared::rng::Rng;
use shared::world::Surface;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Duration;

const RATE: u32 = 44_100;

#[derive(Asset, TypePath, Clone)]
pub struct Pcm(Arc<[f32]>);

pub struct PcmDecoder {
    data: Arc<[f32]>,
    at: usize,
}

impl Iterator for PcmDecoder {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let v = self.data.get(self.at).copied();
        self.at += 1;
        v
    }
}

impl Source for PcmDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(self.data.len() as f32 / RATE as f32))
    }
}

impl Decodable for Pcm {
    type Decoder = PcmDecoder;
    fn decoder(&self) -> PcmDecoder {
        PcmDecoder { data: self.0.clone(), at: 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Step(u8),
    Jump,
    Boost,
    /// Deep rush for dashes.
    Dash,
    /// Bright tick for a perfectly timed boost.
    Clean,
    Vault,
    Land,
    Slam,
    Roll,
    Pad,
    Kick,
    Grab,
    Hook,
    /// Coil discharge.
    Mag,
    /// Canopy snapping open.
    Wing,
    Miss,
    Zip,
    Ring,
    Start,
    Finish,
    /// Stash bag picked up.
    Bag,
    Respawn,
    Click,
    /// Two dull beats.
    Heart,
    /// Needle in, needle out.
    Stim,
    /// A door off its hinges.
    Smash,
    /// A handle and its latch, a door falling to, glass leaves on their rail, and a pane
    /// in pieces.
    Latch,
    Shut,
    Slide,
    Shatter,
    /// A tab pulled and a swallow.
    Can,
    /// Cut out of the world for a moment.
    Phase,
    /// Wheels on a roof.
    Wheels,
    /// Two hands on an obstacle, and one palm past it.
    Plant,
    Sweep,
    /// Menus: moving, choosing, a glove pulled on, gear strapped on.
    Tick,
    Confirm,
    Snap,
    Buckle,
    /// Far off, and right overhead.
    Thunder,
    Crack,
    /// Snow underfoot, soft snow landing, and snow slide scrape.
    Crunch(u8),
    SnowLand,
    SnowSlide,
    /// Shallow wet step, standing-water puddle splash, and wet landing splash.
    WetStep(u8),
    PuddleSplash(u8),
    WetLand,
    /// Into the harbour.
    Splash,
    /// Metallic grab clang when catching a Truss from a lethal fall with timed Shift.
    TrussCatch,
    /// Low molten rumble while rising lava closes in below.
    LavaRumble,
}

impl Sfx {
    const ALL: [Sfx; 67] = {
        use Sfx::*;
        [
            Step(0), Step(1), Step(2), Step(3), Step(4), Step(5), Step(6), Step(7), Step(8), Step(9), Step(10), Step(11), Jump, Boost, Dash, Clean, Vault, Plant, Sweep, Land, Slam, Roll, Pad, Kick, Grab, Hook, Mag, Wing, Miss, Zip, Ring, Start,
            Finish, Bag, Respawn, Click, Heart, Stim, Smash, Latch, Shut, Slide, Shatter, Can, Phase, Wheels, Tick, Confirm, Snap, Buckle, Thunder, Crack, Crunch(0), Crunch(1), Crunch(2), SnowLand, SnowSlide, WetStep(0), WetStep(1), WetStep(2), PuddleSplash(0), PuddleSplash(1), PuddleSplash(2), WetLand, Splash, TrussCatch, LavaRumble,
        ]
    };
}

#[derive(Resource, Default)]
pub struct Sounds(HashMap<Sfx, Handle<Pcm>>);

#[derive(Component, Clone, Copy, PartialEq)]
pub enum Loop {
    Wind,
    Scrape,
    Cable,
    /// Rain all around, and the gusts of a storm.
    Rain,
    Gale,
}

/// One-pole low-pass over noise, the raw material for nearly everything.
struct Hiss {
    rng: Rng,
    low: f32,
    low2: f32,
}

impl Hiss {
    fn new(seed: u64) -> Self {
        Self { rng: Rng::new(seed), low: 0.0, low2: 0.0 }
    }
    /// `cut` in Hz.
    fn next(&mut self, cut: f32) -> f32 {
        let k = 1.0 - (-TAU * cut / RATE as f32).exp();
        let n = self.rng.range(-1.0, 1.0);
        self.low += (n - self.low) * k;
        self.low2 += (self.low - self.low2) * k;
        self.low2 * (6000.0 / cut).sqrt().min(6.0)
    }
}

fn render(secs: f32, mut f: impl FnMut(f32) -> f32) -> Pcm {
    let n = (secs * RATE as f32) as usize;
    let mut v: Vec<f32> = (0..n).map(|i| f(i as f32 / RATE as f32).tanh()).collect();
    // Never end on a click.
    let fade = 400.min(n);
    for i in 0..fade {
        v[n - 1 - i] *= i as f32 / fade as f32;
    }
    Pcm(v.into())
}

/// Noise loop with the ends cross-faded into each other.
fn looped(secs: f32, seed: u64, mut f: impl FnMut(f32, &mut Hiss) -> f32) -> Pcm {
    let (n, x) = ((secs * RATE as f32) as usize, RATE as usize / 4);
    let mut h = Hiss::new(seed);
    let raw: Vec<f32> = (0..n + x).map(|i| f(i as f32 / RATE as f32, &mut h)).collect();
    let v: Vec<f32> = (0..n)
        .map(|i| {
            if i < x {
                let k = i as f32 / x as f32;
                raw[i] * k.sqrt() + raw[n + i] * (1.0 - k).sqrt()
            } else {
                raw[i]
            }
        })
        .collect();
    Pcm(v.into())
}

fn env(t: f32, attack: f32, decay: f32) -> f32 {
    (t / attack).min(1.0) * (-(t - attack).max(0.0) / decay).exp()
}

fn tone(t: f32, f: f32) -> f32 {
    (t * f * TAU).sin()
}

fn synth(s: Sfx) -> Pcm {
    let mut h = Hiss::new(match s {
        Sfx::Step(k) => 100 + k as u64,
        Sfx::Crunch(k) => 200 + k as u64,
        Sfx::WetStep(k) => 300 + k as u64,
        Sfx::PuddleSplash(k) => 400 + k as u64,
        _ => 7,
    });
    match s {
        Sfx::Step(k) => {
            let (floor, k) = (k / 3, (k % 3) as f32);
            match floor {
                // Rubber on concrete.
                0 => render(0.11, move |t| h.next(1500.0 + k * 300.0) * env(t, 0.002, 0.022) * 0.55 + tone(t, (88.0 + k * 10.0) * (1.0 - t * 2.0)) * env(t, 0.002, 0.025) * 0.55),
                // Sheet metal: a dull bong that rings on a little.
                1 => render(0.26, move |t| {
                    let f = 212.0 + k * 23.0;
                    let ring = tone(t, f) * 0.34 + tone(t, f * 2.32) * 0.20 + tone(t, f * 3.87) * 0.09;
                    ring * env(t, 0.001, 0.050) + h.next(2600.0) * env(t, 0.001, 0.014) * 0.55 + tone(t, 96.0) * env(t, 0.002, 0.030) * 0.35
                }),
                // Glass: a tick and a high, short ring.
                2 => render(0.18, move |t| {
                    let f = 1480.0 + k * 170.0;
                    (tone(t, f) * 0.16 + tone(t, f * 1.51) * 0.09) * env(t, 0.001, 0.032) + h.next(5200.0) * env(t, 0.001, 0.008) * 0.45 + tone(t, 128.0) * env(t, 0.002, 0.022) * 0.40
                }),
                // Grass and mats give way.
                _ => render(0.14, move |t| h.next(620.0 + k * 90.0) * env(t, 0.014, 0.034) * 0.80 + tone(t, 62.0) * env(t, 0.008, 0.030) * 0.35),
            }
        }
        Sfx::Jump => render(0.22, move |t| h.next(900.0 + t * 5000.0) * env(t, 0.03, 0.06) * 0.5),
        Sfx::Boost => {
            let mut p = 0.0;
            render(0.5, move |t| {
                p += (140.0 + 420.0 * (t * 5.0).min(1.0)) / RATE as f32;
                h.next(700.0 + 5200.0 * env(t, 0.08, 0.14)) * env(t, 0.035, 0.13) * 0.9 + (p * TAU).sin() * env(t, 0.02, 0.09) * 0.22
            })
        }
        Sfx::Dash => {
            let mut p = 0.0;
            render(0.8, move |t| {
                p += (70.0 + 260.0 * (-t * 9.0).exp()) / RATE as f32;
                let rush = h.next(500.0 + 6500.0 * env(t, 0.05, 0.2)) * env(t, 0.03, 0.22) * 1.1;
                rush + (p * TAU).sin() * env(t, 0.004, 0.13) * 0.55
            })
        }
        Sfx::Clean => render(0.35, move |t| (tone(t, 1760.0) + 0.6 * tone(t, 2637.0) + 0.3 * tone(t, 3520.0)) * env(t, 0.002, 0.07) * 0.22),
        Sfx::Vault => render(0.26, move |t| {
            let slap = env(t, 0.002, 0.018);
            h.next(2400.0) * slap * 0.8 + tone(t, 150.0) * slap * 0.5 + h.next(1700.0) * env((t - 0.03).max(0.0), 0.05, 0.06) * 0.45
        }),
        Sfx::Plant => render(0.34, move |t| {
            // Left and right, not quite together, and the weight that comes after.
            let slap = |u: f32| if u < 0.0 { 0.0 } else { env(u, 0.0015, 0.016) };
            let hands = slap(t) + slap(t - 0.024) * 0.9;
            h.next(1500.0) * hands * 0.75 + tone(t, 118.0 - 90.0 * t) * env(t, 0.003, 0.055) * 0.95 + h.next(700.0) * env((t - 0.06).max(0.0), 0.05, 0.06) * 0.35
        }),
        Sfx::Sweep => render(0.42, move |t| {
            // A dry palm, then air torn past.
            let palm = env(t, 0.001, 0.010);
            let rush = env((t - 0.015).max(0.0), 0.055, 0.085);
            h.next(900.0 + 6800.0 * rush) * (palm * 0.55 + rush * 1.0) + tone(t, 240.0) * palm * 0.30
        }),
        Sfx::Land => render(0.24, move |t| tone(t, 95.0 - 150.0 * t) * env(t, 0.003, 0.05) * 0.95 + h.next(800.0) * env(t, 0.002, 0.04) * 0.6),
        Sfx::Splash => render(1.6, move |t| {
            // The smack, the column that falls back, and bubbles.
            let smack = h.next(1400.0) * env(t, 0.002, 0.07) * 1.2;
            let fall = h.next(2600.0 - 1100.0 * t) * env((t - 0.12).max(0.0), 0.10, 0.42) * 0.55;
            let glug = (0..5).map(|k| { let s = t - 0.35 - 0.17 * k as f32; if s > 0.0 { tone(s, 210.0 + 60.0 * k as f32 + 500.0 * s) * env(s, 0.008, 0.045) * 0.28 } else { 0.0 } }).sum::<f32>();
            smack + fall + glug
        }),
        Sfx::Slam => render(0.7, move |t| tone(t, 62.0 - 30.0 * t) * env(t, 0.003, 0.17) * 1.4 + h.next(520.0) * env(t, 0.002, 0.11) * 1.1),
        Sfx::Roll => render(0.5, move |t| {
            let tumble = 0.55 + 0.45 * (t * 26.0).sin();
            h.next(620.0) * env(t, 0.03, 0.16) * tumble * 1.1 + tone(t, 80.0) * env(t, 0.004, 0.05) * 0.6
        }),
        Sfx::Pad => {
            let mut p = 0.0;
            render(0.75, move |t| {
                p += (120.0 + 720.0 * (1.0 - (-t * 7.0).exp())) / RATE as f32;
                let wob = 1.0 + 0.25 * tone(t, 24.0) * (-t * 6.0).exp();
                ((p * TAU).sin() * 0.5 + (p * TAU * 2.0).sin() * 0.2) * wob * env(t, 0.004, 0.2) + h.next(3000.0) * env(t, 0.01, 0.1) * 0.4
            })
        }
        Sfx::Kick => render(0.32, move |t| tone(t, 130.0 - 160.0 * t) * env(t, 0.002, 0.035) * 0.8 + h.next(1200.0 + 3800.0 * t) * env(t, 0.02, 0.085) * 0.75),
        Sfx::Grab => render(0.16, move |t| h.next(1900.0) * env(t, 0.002, 0.03) * 0.7 + tone(t, 210.0) * env(t, 0.002, 0.02) * 0.3),
        Sfx::Hook => render(0.4, move |t| {
            let zing = tone(t, 1500.0 - 1700.0 * t) * 0.22 + tone(t, 2260.0 - 2400.0 * t) * 0.12;
            zing * env(t, 0.003, 0.11) + h.next(5000.0) * env(t, 0.002, 0.05) * 0.4
        }),
        Sfx::Mag => {
            let mut p = 0.0;
            render(0.6, move |t| {
                p += (95.0 + 900.0 * (-t * 26.0).exp()) / RATE as f32;
                // Buzzing discharge over a low thump.
                let buzz = ((p * TAU * 3.0).sin() * 3.0).tanh() * env(t, 0.001, 0.06) * 0.5;
                let crackle = h.next(7000.0) * env(t, 0.001, 0.09) * (0.5 + 0.5 * tone(t, 73.0)).powi(3) * 1.1;
                // A struck rail ringing behind it.
                let ring = (tone(t, 1870.0) + 0.7 * tone(t, 2903.0) + 0.5 * tone(t, 4211.0)) * env(t, 0.001, 0.10) * 0.16;
                (p * TAU).sin() * env(t, 0.002, 0.12) * 0.9 + buzz + crackle + ring
            })
        }
        Sfx::Wing => render(0.5, move |t| {
            h.next(900.0 + 2500.0 * env(t, 0.03, 0.08)) * env(t, 0.012, 0.11) * 1.2 + tone(t, 70.0) * env(t, 0.004, 0.06) * 0.6
        }),
        Sfx::Miss => render(0.14, move |t| tone(t, 240.0 - 500.0 * t) * env(t, 0.003, 0.04) * 0.4),
        Sfx::Zip => render(0.22, move |t| (tone(t, 880.0) * 0.25 + tone(t, 1333.0) * 0.2 + h.next(4200.0) * 0.4) * env(t, 0.002, 0.05)),
        Sfx::Ring => render(0.7, move |t| {
            let a = (tone(t, 880.0) + 0.5 * tone(t, 1760.0)) * env(t, 0.004, 0.12);
            let u = (t - 0.07).max(0.0);
            (a + (tone(u, 1318.5) + 0.4 * tone(u, 2637.0)) * env(u, 0.004, 0.18)) * 0.28
        }),
        Sfx::Start => render(0.55, move |t| (tone(t, 659.3) + tone(t, 987.8) * 0.8 + tone(t, 1318.5) * 0.4) * env(t, 0.006, 0.16) * 0.28),
        Sfx::Finish => render(1.7, move |t| {
            [(0.0, 659.3), (0.11, 830.6), (0.22, 987.8), (0.33, 1318.5)]
                .iter()
                .filter(|n| t >= n.0)
                .map(|(at, f)| (tone(t - at, *f) + 0.35 * tone(t - at, f * 2.0)) * env(t - at, 0.005, 0.38) * 0.24)
                .sum()
        }),
        Sfx::Bag => render(1.2, move |t| {
            // Zipper, then a rising chime.
            let zip = h.next(5200.0) * env(t, 0.01, 0.07) * (0.55 + 0.45 * (t * 420.0 * TAU).sin());
            let notes: f32 = [(0.06, 587.3), (0.14, 740.0), (0.22, 880.0), (0.30, 1174.7)]
                .iter()
                .filter(|n| t >= n.0)
                .map(|(at, f)| (tone(t - at, *f) + 0.3 * tone(t - at, f * 3.0)) * env(t - at, 0.004, 0.26) * 0.22)
                .sum();
            zip * 0.3 + notes
        }),
        Sfx::Respawn => {
            let mut p = 0.0;
            render(0.45, move |t| {
                p += (300.0 + 900.0 * t) / RATE as f32;
                (p * TAU).sin() * env(t, 0.05, 0.12) * 0.3 + h.next(2600.0) * env(t, 0.09, 0.09) * 0.25
            })
        }
        Sfx::Heart => render(0.42, move |t| {
            let beat = |u: f32, f: f32| if u < 0.0 { 0.0 } else { tone(u, f - 60.0 * u) * env(u, 0.006, 0.045) };
            (beat(t, 58.0) + beat(t - 0.17, 50.0) * 0.75) * 1.1
        }),
        Sfx::Stim => render(0.34, move |t| h.next(6500.0) * env(t, 0.004, 0.07) * 0.9 + tone(t, 900.0 - 1500.0 * t) * env(t, 0.003, 0.03) * 0.25),
        Sfx::Smash => render(0.9, move |t| {
            // The blow, then planks coming down.
            let planks: f32 = [0.09f32, 0.17, 0.24, 0.36, 0.47].iter().map(|at| if t < *at { 0.0 } else { tone(t - at, 190.0 + at * 420.0) * env(t - at, 0.002, 0.03) }).sum();
            h.next(1500.0) * env(t, 0.002, 0.07) * 1.3 + tone(t, 105.0 - 60.0 * t) * env(t, 0.002, 0.09) * 1.0 + planks * 0.42
        }),
        Sfx::Latch => render(0.42, move |t| {
            // Handle down, the bolt out of its plate, and the leaf stirring the air.
            let click = |u: f32, f: f32| if u < 0.0 { 0.0 } else { (tone(u, f) * 0.34 + tone(u, f * 2.71) * 0.15) * env(u, 0.0008, 0.011) };
            let metal = click(t, 880.0) + click(t - 0.058, 1310.0) * 0.9 + click(t - 0.071, 610.0) * 0.7;
            let grit = env(t, 0.0008, 0.006) + if t > 0.058 { env(t - 0.058, 0.0008, 0.007) } else { 0.0 };
            metal + h.next(3400.0) * grit * 0.55 + h.next(520.0) * env((t - 0.07).max(0.0), 0.06, 0.09) * 0.50
        }),
        Sfx::Shut => render(0.62, move |t| {
            // Air pushed ahead of it, the leaf against the frame, the bolt home.
            let u = t - 0.36;
            let air = h.next(420.0 + 500.0 * t) * (t / 0.36).min(1.0).powi(2) * if u < 0.0 { 0.42 } else { (-u * 40.0).exp() * 0.42 };
            if u < 0.0 { return air; }
            let bolt = if u > 0.022 { (tone(u, 1180.0) * 0.26 + tone(u, 2050.0) * 0.12) * env(u - 0.022, 0.0008, 0.013) } else { 0.0 };
            air + tone(u, 104.0 - 60.0 * u) * env(u, 0.002, 0.050) * 1.0 + h.next(1300.0) * env(u, 0.001, 0.020) * 0.75 + bolt
        }),
        Sfx::Slide => render(0.66, move |t| {
            // Rollers on a rail: a rush that swells and slows, and a soft stop.
            let run = (t / 0.09).min(1.0) * (1.0 - (t / 0.50).min(1.0)).powf(0.8);
            let wheels = 0.72 + 0.28 * (t * (92.0 - 70.0 * t) * TAU).sin();
            let stop = if t > 0.47 { tone(t, 142.0) * env(t - 0.47, 0.002, 0.026) * 0.45 + h.next(900.0) * env(t - 0.47, 0.002, 0.014) * 0.35 } else { 0.0 };
            h.next(1500.0 + 1500.0 * run) * run * wheels * 0.62 + tone(t, 2350.0) * env(t, 0.001, 0.007) * 0.12 + stop
        }),
        Sfx::Shatter => render(1.5, {
            let mut r = Rng::new(23);
            // The crack, and then every piece with a pitch of its own as it comes down.
            let bits: Vec<(f32, f32, f32)> = (0..46).map(|k| (0.015 + (k as f32 / 46.0).powf(1.6) * 1.05 + r.range(0.0, 0.05), r.range(2300.0, 7800.0), r.range(0.25, 1.0) * (1.0 - k as f32 / 60.0))).collect();
            move |t| {
                let ring: f32 = bits.iter().filter(|b| t > b.0 && t < b.0 + 0.22).map(|b| tone(t - b.0, b.1) * env(t - b.0, 0.0006, 0.026) * b.2).sum();
                h.next(6800.0) * (env(t, 0.0008, 0.045) * 1.25 + env(t, 0.02, 0.24) * 0.28) + ring * 0.17 + tone(t, 150.0 - 90.0 * t) * env(t, 0.001, 0.035) * 0.60
            }
        }),
        Sfx::Can => render(0.8, move |t| {
            let gulp = |u: f32| if u < 0.0 { 0.0 } else { tone(u, 170.0 + 260.0 * u) * env(u, 0.012, 0.035) };
            h.next(7500.0) * (env(t, 0.001, 0.012) + env((t - 0.02).max(0.0), 0.02, 0.09) * 0.45) * 0.9 + (gulp(t - 0.30) + gulp(t - 0.46) + gulp(t - 0.62)) * 0.55
        }),
        Sfx::Phase => {
            let mut p = 0.0;
            render(0.6, move |t| {
                p += (900.0 - 760.0 * (t * 2.2).min(1.0)) / RATE as f32;
                let shimmer = (p * TAU).sin() * 0.3 + (p * TAU * 1.502).sin() * 0.2;
                shimmer * env(t, 0.02, 0.16) * (0.7 + 0.3 * tone(t, 38.0)) + h.next(5200.0 - 5000.0 * t) * env(t, 0.03, 0.14) * 0.7
            })
        }
        Sfx::Wheels => render(0.35, move |t| h.next(2600.0) * env(t, 0.004, 0.09) * (0.6 + 0.4 * (t * 95.0 * TAU).sin()) + tone(t, 145.0) * env(t, 0.002, 0.03) * 0.7),
        // Short, soft and low: heard a hundred times an hour.
        Sfx::Tick => render(0.035, move |t| tone(t, 720.0) * env(t, 0.0015, 0.006) * 0.22 + h.next(2400.0) * env(t, 0.001, 0.003) * 0.18),
        Sfx::Confirm => render(0.12, move |t| (tone(t, 523.3) * env(t, 0.002, 0.020) + if t > 0.035 { tone(t - 0.035, 784.0) * env(t - 0.035, 0.002, 0.026) } else { 0.0 }) * 0.24),
        Sfx::Snap => render(0.20, move |t| {
            // Cloth drawn over the fingers, and the strap.
            let pull = h.next(1700.0 + 2600.0 * t) * env(t, 0.03, 0.035) * 0.55;
            pull + if t > 0.095 { h.next(4200.0) * env(t - 0.095, 0.001, 0.007) * 0.9 } else { 0.0 }
        }),
        Sfx::Buckle => render(0.24, move |t| {
            let click = |at: f32, f: f32| if t < at { 0.0 } else { (tone(t - at, f) * 0.30 + tone(t - at, f * 1.62) * 0.16) * env(t - at, 0.001, 0.016) };
            click(0.0, 1240.0) + click(0.075, 930.0) + h.next(2400.0) * (env(t, 0.001, 0.006) + if t > 0.075 { env(t - 0.075, 0.001, 0.008) } else { 0.0 }) * 0.5
        }),
        Sfx::Thunder => render(6.5, {
            let mut low = Hiss::new(77);
            let mut r = Rng::new(31);
            // Echoes off the clouds, one rolling into the next.
            let rolls: Vec<(f32, f32, f32)> = (0..11).map(|k| (k as f32 * 0.42 + r.range(0.0, 0.35), r.range(0.35, 1.0) * (1.0 - k as f32 * 0.065), r.range(0.22, 0.75))).collect();
            move |t| {
                let swell: f32 = rolls.iter().filter(|q| t > q.0).map(|q| env(t - q.0, 0.07, q.2) * q.1).sum();
                (low.next(85.0) * 2.6 + h.next(230.0) * 0.8 * (-t * 0.9).exp()) * swell.min(1.7) * 0.85 + tone(t, 34.0 + 5.0 * tone(t, 0.7)) * swell.min(1.0) * 0.16
            }
        }),
        Sfx::Crack => render(1.6, {
            let mut r = Rng::new(9);
            let snaps: Vec<(f32, f32)> = (0..9).map(|k| (r.range(0.0, 0.05 + k as f32 * 0.035), r.range(0.4, 1.0))).collect();
            move |t| {
                let snap: f32 = snaps.iter().filter(|q| t > q.0).map(|q| env(t - q.0, 0.0008, 0.018) * q.1).sum();
                h.next(6500.0) * snap.min(1.6) * 1.1 + h.next(900.0) * env(t, 0.004, 0.22) * 1.0 + tone(t, 58.0 - 14.0 * t) * env(t, 0.004, 0.26) * 0.9
            }
        }),
        Sfx::Crunch(k) => render(0.17, move |t| {
            // Grains giving way one after another under the heel, then the ball of the foot.
            let grit = (0.5 + 0.5 * (t * (1130.0 + 170.0 * k as f32)).sin() * (t * 397.0).sin()).powi(2);
            h.next(2900.0 + 350.0 * k as f32) * (env(t, 0.010, 0.030) + if t > 0.055 { env(t - 0.055, 0.012, 0.028) * 0.8 } else { 0.0 }) * grit * 1.25 + tone(t, 74.0) * env(t, 0.006, 0.026) * 0.30
        }),
        Sfx::SnowLand => render(0.28, move |t| {
            // Soft cushioned landing into snow: muffled low pack thump + dense granular crunch.
            let grit = (0.45 + 0.55 * (t * 980.0).sin() * (t * 421.0).sin()).powi(2);
            tone(t, 64.0 - 24.0 * t) * env(t, 0.012, 0.068) * 0.85
                + h.next(2300.0) * env(t, 0.014, 0.075) * grit * 1.35
                + h.next(4200.0) * env((t - 0.03).max(0.0), 0.015, 0.055) * 0.45
        }),
        Sfx::SnowSlide => render(0.36, move |t| {
            // Powdery snow-scrape burst when dropping into a slide across snow.
            let grain = 0.65 + 0.35 * (t * 640.0).sin();
            h.next(3200.0 - 900.0 * t) * env(t, 0.020, 0.13) * grain * 0.95
                + h.next(1100.0) * env(t, 0.015, 0.09) * 0.45
        }),
        Sfx::WetStep(k) => render(0.14, move |t| {
            // Subtle realistic damp pavement step: muted sole tap + soft low spray.
            let spray = h.next(2600.0 + 280.0 * k as f32) * env(t, 0.005, 0.026) * 0.42;
            let tap = h.next(1050.0) * env(t, 0.002, 0.015) * 0.36 + tone(t, 96.0 + k as f32 * 10.0) * env(t, 0.002, 0.020) * 0.28;
            (spray + tap) * 0.72
        }),
        Sfx::PuddleSplash(k) => {
            let mut r = Rng::new(710 + k as u64);
            let drops: Vec<(f32, f32, f32)> = (0..10)
                .map(|j| (0.014 + j as f32 * 0.018 + r.range(0.0, 0.012), r.range(480.0, 1240.0), r.range(0.22, 0.65)))
                .collect();
            render(0.28, move |t| {
                // Refined shallow-puddle splash: warm low plunge, damped water sheet, gentle droplets.
                let plunge = tone(t, 118.0 - 52.0 * t) * env(t, 0.004, 0.032) * 0.38;
                let sheet = h.next(2850.0 - 1100.0 * t) * env(t, 0.010, 0.062) * 0.56;
                let body = h.next(1120.0) * env(t, 0.006, 0.048) * 0.46;
                let bubble: f32 = drops
                    .iter()
                    .filter(|d| t > d.0 && t < d.0 + 0.042)
                    .map(|d| {
                        let u = t - d.0;
                        tone(u, d.1 + 320.0 * u) * env(u, 0.002, 0.011) * d.2
                    })
                    .sum();
                (plunge + sheet + body + bubble * 0.14) * 0.68
            })
        }
        Sfx::WetLand => {
            let mut r = Rng::new(799);
            let drops: Vec<(f32, f32, f32)> = (0..14)
                .map(|j| (0.015 + j as f32 * 0.019 + r.range(0.0, 0.014), r.range(420.0, 1320.0), r.range(0.25, 0.72)))
                .collect();
            render(0.38, move |t| {
                let impact = tone(t, 86.0 - 36.0 * t) * env(t, 0.004, 0.056) * 0.66;
                let spray = h.next(3050.0 - 1200.0 * t) * env(t, 0.010, 0.105) * 0.62;
                let body = h.next(1020.0) * env(t, 0.007, 0.080) * 0.52;
                let bubble: f32 = drops
                    .iter()
                    .filter(|d| t > d.0 && t < d.0 + 0.046)
                    .map(|d| {
                        let u = t - d.0;
                        tone(u, d.1 + 290.0 * u) * env(u, 0.002, 0.012) * d.2
                    })
                    .sum();
                (impact + spray + body + bubble * 0.15) * 0.68
            })
        }
        Sfx::TrussCatch => render(0.38, move |t| {
            // Tactile metallic truss rung grab: firm palm slap + hollow steel ring + low arrest thump.
            let slap = h.next(2400.0) * env(t, 0.001, 0.018) * 0.90;
            let ring = (tone(t, 640.0) * 0.40 + tone(t, 1185.0) * 0.28 + tone(t, 1890.0) * 0.14) * env(t, 0.001, 0.11);
            let thump = tone(t, 92.0 - 30.0 * t) * env(t, 0.003, 0.065) * 0.72;
            slap + ring + thump
        }),
        Sfx::LavaRumble => render(2.2, move |t| {
            // Deep subterranean magma boil & rumble.
            let swell = (t / 0.45).min(1.0) * (1.0 - ((t - 1.55) / 0.65).clamp(0.0, 1.0));
            let sub = tone(t, 38.0 + (t * 2.1).sin() * 5.0) * 0.55 + tone(t, 56.0 + (t * 1.4).cos() * 4.0) * 0.30;
            let boil = h.next(180.0 + (t * 3.0).sin() * 60.0) * 0.35;
            (sub + boil) * swell
        }),
        Sfx::Click => render(0.05, move |t| tone(t, 1250.0) * env(t, 0.001, 0.009) * 0.35),
    }
}

pub struct AudioFx;

impl Plugin for AudioFx {
    fn build(&self, app: &mut App) {
        // Without speakers (the tests) there is nothing to play on, and Bevy's player
        // takes speakers for granted. The sounds are still made.
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            app.add_audio_source::<Pcm>();
        } else {
            app.init_asset::<Pcm>();
        }
        app.add_systems(Startup, setup);
    }
}

fn setup(mut commands: Commands, mut pcm: ResMut<Assets<Pcm>>) {
    commands.insert_resource(Sounds(Sfx::ALL.into_iter().map(|s| (s, pcm.add(synth(s)))).collect()));
    let loops = [
        (Loop::Wind, looped(5.0, 1, |t, h| h.next(520.0 + 160.0 * (t * 1.9).sin()) * (0.8 + 0.2 * (t * 0.7 * TAU / 5.0).sin()))),
        (Loop::Scrape, looped(2.0, 2, |t, h| h.next(2300.0) * (0.7 + 0.3 * (t * 61.0).sin()) * 0.7)),
        (Loop::Rain, looped(6.0, 4, {
            let mut wide = Hiss::new(44);
            let mut drip = Rng::new(45);
            let (mut left, mut tick) = (0.0f32, 0.0f32);
            move |t, h| {
                // A hiss of thousands, and single drops on tin close by.
                if drip.f() < 26.0 / RATE as f32 {
                    (left, tick) = (drip.range(0.25, 1.0), drip.range(900.0, 2600.0));
                }
                left *= 1.0 - 210.0 / RATE as f32;
                h.next(5200.0) * 0.34 + wide.next(900.0) * 0.30 + tone(t, tick) * left * 0.10
            }
        })),
        (Loop::Gale, looped(9.0, 5, |t, h| h.next(300.0 + 170.0 * (t * TAU / 4.5).sin()) * (0.62 + 0.38 * (t * TAU / 3.0).sin() * (t * TAU / 9.0).cos()))),
        (Loop::Cable, looped(2.0, 3, |t, h| (tone(t, 310.0) * 0.12 + tone(t, 465.0) * 0.08) * (0.6 + 0.4 * tone(t, 27.0)) + h.next(3600.0) * 0.35)),
    ];
    for (kind, data) in loops {
        commands.spawn((
            kind,
            AudioPlayer(pcm.add(data)),
            PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() },
        ));
    }
}

/// What the city is made of, for what it sounds like under a shoe.
#[derive(Resource)]
pub struct Floor {
    made_of: Vec<Surface>,
}

impl Floor {
    fn new(city: &shared::city::City) -> Self {
        // In the order the world has them; whatever comes after is a door.
        Self { made_of: city.solids.iter().filter(|s| s.collides()).map(|s| s.surface).collect() }
    }

    /// 0 stone, 1 metal, 2 glass, 3 soft: below the feet, or beside them on a wall.
    pub fn under(&self, p: &PlayerSim, world: &shared::BoxWorld) -> u8 {
        let (from, way) = match p.wall_normal().filter(|_| !p.grounded) {
            Some(n) => (p.pos + Vec3::Y * 0.8, -n),
            None => (p.pos + Vec3::Y * 0.3, Vec3::NEG_Y),
        };
        world.pick(from, way, 1.6).map_or(0, |(i, h)| sounds_like(self.made_of.get(i).copied().unwrap_or(Surface::Pane), h.normal.y > 0.5))
    }
}

fn sounds_like(s: Surface, top: bool) -> u8 {
    match s {
        Surface::Metal | Surface::Duct | Surface::RunnerRed | Surface::RunnerOrange | Surface::RunnerCyan | Surface::RunnerYellow | Surface::Beacon | Surface::Sign => 1,
        Surface::Skylight | Surface::Solar | Surface::Shop | Surface::Pane => 2,
        // Their roofs are roofs like any other.
        Surface::FacadeGlass if !top => 2,
        Surface::Grass | Surface::MatRed | Surface::Carpet => 3,
        _ => 0,
    }
}

/// Another city, another floor.
pub fn floor(mut commands: Commands, city: Res<crate::city_view::CityRes>) {
    if city.is_changed() {
        commands.insert_resource(Floor::new(&city.city));
    }
}

/// Quiet answers to whatever is done in menus.
pub fn interface(mut commands: Commands, sounds: Option<Res<Sounds>>, settings: Res<Settings>, menu: Res<crate::menu::Menu>, profile: Res<crate::profile::Profile>, mut last: Local<Option<(crate::menu::Page, usize, shared::loadout::Loadout, Settings)>>) {
    let now = (menu.page, menu.at(), profile.data.loadout, settings.clone());
    let before = last.replace(now.clone());
    let (Some(sounds), Some(b)) = (sounds, before) else { return };
    let (l, was) = (&now.2, &b.2);
    let s = if (l.glove, l.glove_skin) != (was.glove, was.glove_skin) {
        (Sfx::Snap, 0.7)
    } else if l != was {
        (Sfx::Buckle, 0.6)
    } else if menu.page != b.0 {
        (Sfx::Confirm, 0.5)
    } else if menu.page != crate::menu::Page::Closed && *settings != b.3 {
        (Sfx::Confirm, 0.4)
    } else if now.1 != b.1 {
        (Sfx::Tick, 0.5)
    } else {
        return;
    };
    play(&mut commands, &sounds, s.0, s.1 * settings.audio.master * settings.audio.sfx, 1.0);
}

/// Queue a one-shot.
pub fn play(commands: &mut Commands, sounds: &Sounds, s: Sfx, volume: f32, speed: f32) {
    if volume > 0.004
        && let Some(h) = sounds.0.get(&s)
    {
        commands.spawn((
            AudioPlayer(h.clone()),
            PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(volume), speed, ..default() },
        ));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn react(
    mut commands: Commands,
    sounds: Res<Sounds>,
    player: Res<Player>,
    mut trials: ResMut<Trials>,
    settings: Res<Settings>,
    (floor, city): (Res<Floor>, Res<crate::city_view::CityRes>),
    room: Res<crate::room::Room>,
    mut n: Local<u32>,
) {
    let v = settings.audio.master * settings.audio.sfx;
    let mut out = |s: Sfx, vol: f32, speed: f32| play(&mut commands, &sounds, s, vol * v, speed);
    let outdoors = city.city.house_at(player.sim.pos).is_none();
    let snowy = outdoors && (room.air.snow > 0.05 || room.air.white > 0.15);
    let wetness = room.air.wet.max(room.air.rain);
    let rainy = outdoors && !snowy && wetness > 0.10;
    let puddle = if rainy { shared::climate::puddle_depth(Vec2::new(player.sim.pos.x, player.sim.pos.z), wetness) } else { 0.0 };
    for e in &player.events {
        *n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let vary = 0.94 + (*n >> 16 & 0xFF) as f32 / 255.0 * 0.12;
        let pick = (*n >> 20) as u8 % 3;
        match e {
            MoveEvent::Step if snowy && player.sim.grounded => out(Sfx::Crunch(pick), 0.44 + player.sim.speed() * 0.014, vary),
            MoveEvent::Step if rainy && player.sim.grounded => {
                if puddle > 0.20 {
                    out(Sfx::PuddleSplash(pick), 0.46 + player.sim.speed() * 0.015, vary);
                } else {
                    out(Sfx::WetStep(pick), 0.36 + player.sim.speed() * 0.013, vary);
                }
            }
            MoveEvent::Step => out(Sfx::Step(floor.under(&player.sim, &city.world) * 3 + pick), 0.30 + player.sim.speed() * 0.012, vary),
            MoveEvent::Jump => out(Sfx::Jump, 0.5, vary),
            MoveEvent::Land { impact } if snowy => out(Sfx::SnowLand, (impact * 0.060).clamp(0.20, 0.92), vary),
            MoveEvent::Land { impact } if rainy => {
                out(Sfx::WetLand, (impact * 0.062).clamp(0.22, 0.95), vary);
                if puddle > 0.20 {
                    out(Sfx::PuddleSplash(pick), (impact * 0.05).clamp(0.25, 0.80), vary * 0.92);
                }
            }
            MoveEvent::Land { impact } => out(Sfx::Land, (impact * 0.055).clamp(0.15, 0.9), vary),
            MoveEvent::HardLanding { .. } => {
                out(Sfx::Slam, 1.0, 1.0);
                if rainy {
                    out(Sfx::WetLand, 0.95, 0.88);
                } else if snowy {
                    out(Sfx::SnowLand, 0.85, 0.85);
                }
            }
            MoveEvent::Rolled(r) if r.damage <= 0.0 && r.grade == RollGrade::Crisp && r.lead > 0.0 => out(Sfx::Clean, 0.22, 1.25),
            MoveEvent::Rolled(_) => {}
            MoveEvent::MatLanding => out(Sfx::Slam, 0.55, 1.35),
            MoveEvent::Struck { .. } => {
                out(Sfx::Smash, 1.0, 0.8);
                out(Sfx::Slam, 1.0, 1.15);
                out(Sfx::Kick, 0.9, 0.55);
            }
            MoveEvent::Splash => out(Sfx::Splash, 1.0, 1.0),
            MoveEvent::Died => out(Sfx::Slam, 1.0, 0.75),
            // Only a breath: the rest is wind, and that comes with the speed.
            MoveEvent::Dive => out(Sfx::Sweep, 0.28, 0.62 * vary),
            MoveEvent::Respawned => out(Sfx::Respawn, 0.7, 1.0),
            MoveEvent::Spark(_) => {}
            MoveEvent::GearDenied => out(Sfx::Miss, 0.5, 0.85),
            MoveEvent::StimIn => {
                out(Sfx::Stim, 0.8, 1.0);
                out(Sfx::Pad, 0.4, 1.4);
            }
            MoveEvent::StimOut(_) => out(Sfx::Stim, 0.7, 0.75),
            MoveEvent::Overdose => out(Sfx::Heart, 1.0, 0.6),
            MoveEvent::Pulse(_) => {
                out(Sfx::Slam, 0.55, 1.7);
                out(Sfx::Dash, 0.6, 1.3);
            }
            MoveEvent::Reset => {
                out(Sfx::Clean, 0.6, 0.75);
                out(Sfx::Pad, 0.45, 1.5);
            }
            MoveEvent::Jets => out(Sfx::Boost, 0.8, 0.85),
            MoveEvent::RocketBlast(_) => {
                out(Sfx::Slam, 0.95, 0.55);
                out(Sfx::Boost, 0.85, 0.62);
            }
            MoveEvent::Updraft => out(Sfx::Sweep, 0.35, 1.15),
            MoveEvent::Blink { .. } => {
                out(Sfx::Zip, 0.8, 0.6);
                out(Sfx::Clean, 0.45, 1.4);
            }
            MoveEvent::SpringSet(_) => out(Sfx::Grab, 0.6, 1.5),
            MoveEvent::Powergrip(on) => out(Sfx::Grab, 0.6, if *on { 1.3 } else { 0.8 }),
            MoveEvent::HookFired(_) | MoveEvent::Roped(_) => out(Sfx::Hook, 0.7, vary),
            MoveEvent::AxeStuck(_) => {
                out(Sfx::Hook, 0.45, 1.3);
                out(Sfx::Kick, 0.7, 1.35);
            }
            MoveEvent::Pierce(_) => {
                out(Sfx::Dash, 0.75, 1.25);
                out(Sfx::Phase, 0.35, 1.6);
            }
            MoveEvent::LinePole(_) | MoveEvent::LineBack(_) => out(Sfx::Grab, 0.6, 1.2),
            MoveEvent::LineSet(..) => {
                out(Sfx::Hook, 0.7, 0.8);
                out(Sfx::Zip, 0.7, 1.2);
            }
            MoveEvent::Parry(_) => {
                out(Sfx::Clean, 0.8, 0.8);
                out(Sfx::Dash, 0.9, 1.05);
            }
            MoveEvent::Through { .. } => out(Sfx::Phase, 0.9, vary),
            MoveEvent::AutoPhase(on) => out(Sfx::Phase, 0.35, if *on { 1.5 } else { 1.1 }),
            MoveEvent::Deck(on) => out(Sfx::Wheels, 0.7, if *on { 1.0 } else { 0.8 }),
            MoveEvent::DeckArmed(on) => out(Sfx::Click, 0.5, if *on { 1.4 } else { 0.9 }),
            MoveEvent::Uncapped(on) => out(Sfx::Mag, 0.8, if *on { 0.7 } else { 0.5 }),
            MoveEvent::Scope(on) => out(Sfx::Click, 0.5, if *on { 1.2 } else { 0.9 }),
            MoveEvent::Radio(_) => out(Sfx::Click, 0.6, 0.8),
            MoveEvent::Drink => out(Sfx::Can, 0.8, 1.0),
            MoveEvent::CanThrown { .. } => out(Sfx::Jump, 0.6, 1.4),
            MoveEvent::Upshift => {
                out(Sfx::Boost, 0.95, 0.75);
                out(Sfx::Slam, 0.5, 1.5);
            }
            // Those are heard from where they are, whoever opens them.
            MoveEvent::Door { .. } => {}
            MoveEvent::TrussCatch => {
                out(Sfx::TrussCatch, 0.95, vary);
                out(Sfx::Clean, 0.30, 1.15);
            }
            MoveEvent::RebornMagGrip(on) => out(Sfx::Snap, 0.55, if *on { 1.15 } else { 0.85 }),
            MoveEvent::RebornSurge => {
                out(Sfx::Stim, 0.72, 1.08);
                out(Sfx::Sweep, 0.50, 1.25);
            }
            MoveEvent::HookMissed => out(Sfx::Miss, 0.6, 1.0),
            MoveEvent::HookReleased => out(Sfx::Jump, 0.6, 1.1),
            // The better the timing, the brighter the ring.
            MoveEvent::Boost(b) => match b.grade {
                BoostGrade::Crisp => out(Sfx::Clean, 0.65, 1.0),
                BoostGrade::Good => out(Sfx::Clean, 0.35, 0.8),
                BoostGrade::Fail => out(Sfx::Miss, 0.45, 1.1),
            },
            MoveEvent::Charged => out(Sfx::Click, 0.5, 1.7),
            MoveEvent::Denied(Denied::Charge) => out(Sfx::Click, 0.25, 0.6),
            MoveEvent::Denied(_) => out(Sfx::Miss, 0.3, 0.7),
            // A quiet tick: higher for Speed, lower for Monkey.
            MoveEvent::VaultMode(m) => out(Sfx::Click, 0.45, if *m == VaultMode::Speed { 1.35 } else { 0.95 }),
            MoveEvent::Banked { chain, .. } if *chain >= 6 => out(Sfx::Start, 0.45, 1.2),
            MoveEvent::Banked { .. } => {}
            MoveEvent::Trick(t) => match t {
                Trick::LongJump | Trick::Slj => out(Sfx::Boost, 0.75, vary),
                Trick::EdgeJump => out(Sfx::Boost, 0.45, vary * 1.18),
                Trick::HighJump | Trick::SlideJump => out(Sfx::Jump, 0.7, vary * 1.12),
                Trick::Failboost => out(Sfx::Kick, 0.4, 0.8),
                // Boosts climb in pitch as the combo grows.
                Trick::Wcb | Trick::DoubleWcb | Trick::TripleWcb => out(Sfx::Boost, 0.85, 1.05 + player.sim.flow.tier as f32 * 0.05),
                // Two hands and a thump; higher up, the push after it. Or one and a rush.
                Trick::Vault => out(Sfx::Plant, 0.75, vary),
                Trick::SpeedVault | Trick::LedgeVault => out(Sfx::Sweep, 0.80, vary),
                Trick::MonkeyHop => {
                    out(Sfx::Plant, 0.85, vary * 0.94);
                    out(Sfx::Boost, 0.45, 1.25);
                }
                Trick::WallrunDash | Trick::ChargedDash | Trick::DownshiftDash | Trick::DoubleWallrunDash | Trick::CoilDash | Trick::DropDash | Trick::SpringboardDash | Trick::DropdownDash | Trick::CoilVaultDash => {
                    out(Sfx::Kick, 0.6, 1.1);
                    out(Sfx::Dash, 0.8, 0.95 + player.sim.flow.tier as f32 * 0.04);
                }
                Trick::Ledge | Trick::WallClimb | Trick::Dropdown => out(Sfx::Grab, 0.6, vary),
                Trick::Wallrun => out(Sfx::Grab, 0.5, 1.2),
                Trick::DoubleWallrun => out(Sfx::Kick, 0.55, 1.35),
                Trick::WallKick => out(Sfx::Kick, 0.8, vary),
                Trick::Coil => out(Sfx::Jump, 0.35, 1.5),
                Trick::Slide => {
                    if snowy {
                        out(Sfx::SnowSlide, 0.62, vary);
                    } else if rainy {
                        out(Sfx::PuddleSplash(pick), 0.65, vary * 0.95);
                    } else {
                        out(Sfx::Roll, 0.4, 1.35);
                    }
                }
                Trick::Roll => {
                    out(Sfx::Roll, 0.85, vary);
                    if rainy {
                        out(Sfx::WetLand, 0.60, vary * 1.05);
                    } else if snowy {
                        out(Sfx::SnowLand, 0.50, vary * 1.05);
                    }
                }
                Trick::Springboard | Trick::SpringPad => out(Sfx::Pad, 0.75, 1.0),
                Trick::Wingsuit | Trick::WingVault => out(Sfx::Wing, 0.75, vary),
                Trick::WingDash => {
                    out(Sfx::Wing, 0.7, 1.1);
                    out(Sfx::Dash, 0.7, 1.0);
                }
                // These make their own noise.
                Trick::Pulse | Trick::Reset | Trick::JetJump | Trick::Blink | Trick::Tether | Trick::Axe | Trick::Pierce | Trick::Parry | Trick::PhaseThrough | Trick::PropPhase | Trick::Upshift | Trick::DoorSmash => {}
                Trick::TetherLaunch | Trick::AxeLeap | Trick::StimLeap | Trick::CanHop => out(Sfx::Boost, 0.75, vary),
                Trick::TetherCancel | Trick::ZipCancel => {
                    out(Sfx::Zip, 0.8, 0.8);
                    out(Sfx::Boost, 0.7, 1.0);
                }
                Trick::SpringVault => {
                    out(Sfx::Vault, 0.7, 1.1);
                    out(Sfx::Pad, 0.6, 1.3);
                }
                Trick::DeckLanding => out(Sfx::Dash, 0.6, 1.1),
                Trick::Ollie => out(Sfx::Wheels, 0.6, 1.3),
                Trick::Zipline => out(Sfx::Zip, 0.7, 1.0),
                Trick::MagBounce | Trick::MagBoost | Trick::MagJump => out(Sfx::Mag, 0.8, vary),
                Trick::MagDash | Trick::MagVaultDash | Trick::MagFallCancel => {
                    out(Sfx::Mag, 0.7, 1.25);
                    out(Sfx::Dash, 0.7, 1.05);
                }
                Trick::GrappleDash | Trick::GrappleWallDash | Trick::GrappleVaultDash | Trick::Downshift => out(Sfx::Dash, 0.8, 0.9),
                Trick::Downslam => out(Sfx::Dash, 0.95, 0.7),
                Trick::GrappleHigh | Trick::GrappleCancel | Trick::GrappleCoil | Trick::StimHop | Trick::StimReset => out(Sfx::Boost, 0.8, 1.15),
                Trick::RailHang | Trick::Clamp => out(Sfx::Grab, 0.8, 0.7),
                Trick::Glide | Trick::FallCancel => out(Sfx::Wing, 0.75, vary),
                Trick::GlideBoost | Trick::WingBoost => {
                    out(Sfx::Wing, 0.8, 1.2);
                    out(Sfx::Dash, 0.5, 1.15);
                }
                // The shot itself makes the noise.
                Trick::Grapple => {}
                // Reborn moveset cues.
                Trick::ShiftDash => {
                    out(Sfx::Kick, 0.55, 1.25);
                    out(Sfx::Dash, 0.78, 1.15);
                }
                Trick::SwingBar => out(Sfx::Grab, 0.80, 1.18),
                Trick::SwingLaunch => {
                    out(Sfx::Kick, 0.75, 1.15);
                    out(Sfx::Boost, 0.85, 1.22);
                }
                Trick::BillboardRun => out(Sfx::Grab, 0.65, 1.32),
                Trick::SlideVault => {
                    out(Sfx::Sweep, 0.82, 1.12);
                    out(Sfx::Dash, 0.55, 1.08);
                }
                Trick::RebornGrapple => out(Sfx::Zip, 0.72, 1.15),
                Trick::Paraglide => out(Sfx::Wing, 0.75, 1.08),
                Trick::FlowStride => out(Sfx::Sweep, 0.68, 1.18),
                Trick::TrussClimb => out(Sfx::Grab, 0.62, vary),
                Trick::TrussCatch => {}
                Trick::LedgeHang => out(Sfx::Grab, 0.65, vary),
                Trick::RebornMagGrip | Trick::RebornSurge => {}
                Trick::Pogo => {
                    out(Sfx::Boost, 0.85, 1.18);
                    out(Sfx::Clean, 0.6, 1.1);
                }
                Trick::PropDash => out(Sfx::Dash, 0.78, 1.15),
                Trick::WallParry => {
                    out(Sfx::Clean, 0.85, 1.25);
                    out(Sfx::Boost, 0.75, 1.1);
                }
                Trick::RocketJump => out(Sfx::Slam, 0.85, 0.72),
                Trick::Updraft => out(Sfx::Wing, 0.68, 1.18),
                // V11b 1:1 PARKOUR Reborn Beta movement tech audio cues.
                Trick::Afterboost => {
                    out(Sfx::Clean, 0.88, 1.28);
                    out(Sfx::Boost, 0.72, 1.18);
                }
                Trick::Powerslide => out(Sfx::Sweep, 0.78, 0.96),
                Trick::PowerslideCancel | Trick::Sidestep => {
                    out(Sfx::Kick, 0.65, 1.18);
                    out(Sfx::Dash, 0.70, 1.16);
                }
                Trick::Wumpy | Trick::Gumpy | Trick::GodGumpy | Trick::Mumpy => {
                    out(Sfx::Boost, 0.85, 1.22);
                    out(Sfx::Clean, 0.55, 1.18);
                }
                Trick::Boing | Trick::MagBoing => out(Sfx::Kick, 0.72, 1.26),
                Trick::Capy | Trick::Zigzag | Trick::Cornercut => out(Sfx::Dash, 0.68, 1.20),
                Trick::CoilSlideEnd | Trick::CoilTrimp | Trick::MagTrimp => out(Sfx::Sweep, 0.70, 1.24),
                Trick::WallrunDive => out(Sfx::Dash, 0.74, 1.05),
                Trick::Dropkick => out(Sfx::Kick, 0.88, 0.88),
                Trick::PoolDive => out(Sfx::Sweep, 0.85, 0.72),
                Trick::WaveDash | Trick::Windmill | Trick::SwingKick | Trick::MagLaunch => {
                    out(Sfx::Dash, 0.80, 1.24);
                    out(Sfx::Boost, 0.68, 1.15);
                }
                Trick::SpringHookLaunch | Trick::SpringClutch => {
                    out(Sfx::Pad, 0.72, 1.28);
                    out(Sfx::Grab, 0.55, 1.15);
                }
                Trick::CableBoost => out(Sfx::Zip, 0.76, 1.26),
            },
            MoveEvent::Afterboost { good, .. } => {
                if *good {
                    out(Sfx::Clean, 0.92, 1.32);
                    out(Sfx::Dash, 0.70, 1.25);
                } else {
                    out(Sfx::Tick, 0.65, 0.72);
                }
            }
            MoveEvent::PoolSplash(_) => out(Sfx::Sweep, 0.95, 0.64),
            MoveEvent::DropkickHit(_) => out(Sfx::Smash, 0.86, 1.05),
            MoveEvent::LeverPulled { .. } => {
                out(Sfx::Latch, 0.90, 0.82);
                out(Sfx::Clean, 0.50, 0.95);
            }
            MoveEvent::SpringHook => out(Sfx::Pad, 0.76, 1.22),
        }
    }
    for c in trials.cues.drain(..) {
        match c {
            Cue::Start => out(Sfx::Start, 0.8, 1.0),
            Cue::Split(d) => out(Sfx::Ring, 0.8, if d.is_some_and(|d| d < 0.0) { 1.12 } else { 1.0 }),
            Cue::Finish { best } => out(Sfx::Finish, 0.9, if best { 1.0 } else { 0.84 }),
            Cue::Count => out(Sfx::Ring, 0.8, 0.62),
        }
    }
}

/// The heart under a stim: how long since its last beat, for whatever pulses along.
#[derive(Resource)]
pub struct Pulse(pub f32);
impl Default for Pulse {
    fn default() -> Self {
        Self(10.0)
    }
}

/// It beats faster and louder the emptier the gauge gets.
pub fn heartbeat(mut commands: Commands, player: Res<Player>, mut pulse: ResMut<Pulse>, sounds: Res<Sounds>, settings: Res<Settings>, time: Res<Time>) {
    pulse.0 += time.delta_secs();
    let hurt = (1.0 - player.sim.health / 100.0).clamp(0.0, 1.0);
    let Some(used) = player.sim.stim_used(&player.tune) else {
        // Hurt badly, a heart is heard too: low, and slower the better it gets.
        if hurt > 0.35 && player.sim.state != MoveState::Dead && pulse.0 > 1.0 / (0.9 + 0.8 * hurt) {
            pulse.0 = 0.0;
            play(&mut commands, &sounds, Sfx::Heart, settings.audio.master * settings.audio.sfx * 0.45 * hurt, 0.85);
        }
        return;
    };
    let rate = 1.2 + 2.0 * used * used;
    if pulse.0 > 1.0 / rate {
        pulse.0 = 0.0;
        play(&mut commands, &sounds, Sfx::Heart, settings.audio.master * settings.audio.sfx * (0.35 + 0.65 * used), 1.0 + 0.25 * used);
    }
}

pub fn loops(player: Res<Player>, settings: Res<Settings>, (room, city): (Res<crate::room::Room>, Res<crate::city_view::CityRes>), mut q: Query<(&Loop, &mut AudioSink)>, mut level: Local<[f32; 5]>, time: Res<Time>) {
    let p = &player.sim;
    let v = p.vel.length();
    let ease = 1.0 - (-9.0 * time.delta_secs()).exp();
    // Walls keep most of the weather out, for the ears as well.
    let out = if city.city.house_at(p.pos).is_some() { 0.30 } else { 1.0 };
    for (kind, mut sink) in &mut q {
        let (want, speed) = match kind {
            // It is the air that rushes: hardly there on foot, and full only in a real fall.
            Loop::Wind => {
                let open = if p.grounded || p.state.is_wallrun() { 0.45 } else if p.state == MoveState::Dive { 1.35 } else { 1.0 };
                (((v - 7.0) / 34.0).clamp(0.0, 1.0).powf(1.6) * 0.80 * open + 0.018, 0.70 + (v / 40.0).min(1.2) * 0.75)
            }
            Loop::Scrape => {
                let on = matches!(p.state, MoveState::Slide | MoveState::Skate) || p.state.is_wallrun();
                let weather_pitch = if p.state == MoveState::Slide && out > 0.5 {
                    if room.air.snow > 0.05 || room.air.white > 0.15 { 0.82 } else if room.air.wet > 0.15 || room.air.rain > 0.05 { 1.24 } else { 1.0 }
                } else {
                    1.0
                };
                (if on { 0.10 + v * 0.008 } else { 0.0 }, (0.7 + v * 0.025) * weather_pitch)
            }
            Loop::Rain => (0.55 * room.air.rain.powf(0.7) * out, (0.92 + 0.16 * room.air.rain) * (0.55 + 0.45 * out)),
            Loop::Gale => ((0.42 * room.air.storm + 0.12 * room.air.snow) * out, (0.9 + 0.2 * room.air.wind) * (0.6 + 0.4 * out)),
            Loop::Cable => (if p.state == MoveState::Zipline { 0.32 } else { 0.0 }, 0.6 + v * 0.032),
        };
        let l = &mut level[*kind as usize];
        *l += (want - *l) * ease;
        let gain = if *kind == Loop::Wind { settings.audio.wind } else { settings.audio.sfx };
        sink.set_volume(Volume::Linear(*l * settings.audio.master * gain));
        sink.set_speed(speed.clamp(0.4, 2.2));
    }
}

/// The stations of the pocket radio. Everything on them is composed right here.
pub const STATION: [&str; STATIONS as usize] = ["NIGHT DRIVE", "RAIN TAPE", "ROOFTOP PULSE", "BLUE HOUR"];

/// One bar-by-bar loop: tempo, chords as semitones from A1, and which voices play.
fn compose(station: u8) -> Pcm {
    // Beats a minute, chord roots, major or minor thirds, drums, swing, brightness.
    let (bpm, chords, drums, swing, bright): (f32, &[(i32, i32)], f32, f32, f32) = match station {
        1 => (104.0, &[(0, 3), (-4, 4), (3, 4), (-2, 4)], 1.0, 0.0, 1.0),
        2 => (78.0, &[(5, 3), (10, 4), (3, 4), (8, 3)], 0.7, 0.16, 0.45),
        3 => (124.0, &[(0, 3), (0, 3), (-4, 4), (-2, 4)], 1.1, 0.0, 0.85),
        _ => (62.0, &[(0, 4), (7, 3), (-3, 3), (5, 4)], 0.0, 0.0, 0.35),
    };
    let beat = 60.0 / bpm;
    let bars = 8;
    let secs = beat * 4.0 * bars as f32;
    let hz = |semi: i32| 55.0 * 2f32.powf(semi as f32 / 12.0);
    let mut h = Hiss::new(900 + station as u64);
    let mut low = [0.0f32; 2];
    let n = (secs * RATE as f32) as usize;
    let mut out = Vec::with_capacity(n);
    let saw = |t: f32, f: f32| 2.0 * (t * f).fract() - 1.0;
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let at = t / beat;
        let bar = (at / 4.0) as usize;
        let (root, third) = chords[bar % chords.len()];
        // Swung eighths and straight sixteenths.
        let eighth = { let e = at * 2.0; let k = e.fract(); let late = if e as i32 % 2 == 1 { swing } else { 0.0 }; ((e as i32), (k - late).max(0.0) * beat * 0.5, k >= late) };
        let sixteenth = (at * 4.0) as i32;
        let since16 = (at * 4.0).fract() * beat * 0.25;
        // Pad: root, third, fifth and seventh, two voices each, breathing with the kick.
        let duck = 1.0 - 0.45 * drums.min(1.0) * (-at.fract() * 5.0).exp();
        let mut pad = 0.0;
        for (k, s) in [0, third, 7, third + 7].into_iter().enumerate() {
            let f = hz(root + 24 + s);
            pad += saw(t, f * 1.003) + saw(t + 0.37, f * 0.997) + (t * f * 0.5 * TAU).sin() * 0.4 * (k == 0) as u8 as f32;
        }
        let cut = (500.0 + 1500.0 * bright + 500.0 * (t * TAU / secs * 2.0).sin()) * TAU / RATE as f32;
        low[0] += (pad - low[0]) * cut.min(0.9);
        low[1] += (low[0] - low[1]) * cut.min(0.9);
        let mut v = low[1] * 0.045 * duck;
        // Bass on the eighths, an octave up now and then.
        if drums > 0.0 && eighth.2 {
            let up = if eighth.0 % 8 == 6 { 12 } else { 0 };
            let f = hz(root + up);
            v += ((t * f * TAU).sin() * 0.7 + saw(t, f) * 0.18 * bright) * env(eighth.1, 0.006, 0.16) * 0.40 * duck;
        }
        // An arpeggio over it, or slow bells when there are no drums.
        let steps = [0, 7, 12, third + 12, 19, 12, 7, third + 12];
        if drums > 0.0 {
            let f = hz(root + 36 + steps[(sixteenth % 8) as usize]);
            v += ((t * f * TAU).sin() + 0.35 * saw(t, f) * bright) * env(since16, 0.003, 0.07) * 0.085;
        } else {
            let f = hz(root + 36 + steps[(at as usize) % 8]);
            v += ((t * f * TAU).sin() + 0.3 * (t * f * 2.01 * TAU).sin()) * env(at.fract() * beat, 0.02, 0.5) * 0.16;
        }
        // Kick on every beat or on one and three, snare or clap on two and four, hats.
        if drums > 0.0 {
            let four = station != 2;
            let b = at as i32 % 4;
            let since = at.fract() * beat;
            if four || b % 2 == 0 {
                v += tone(since, 48.0 + 90.0 * (-since * 32.0).exp()) * env(since, 0.002, 0.10) * 0.62 * drums;
            }
            if b % 2 == 1 {
                v += (h.next(2600.0) * 0.75 + tone(since, 185.0) * 0.3) * env(since, 0.002, 0.07) * 0.42 * drums;
            }
            if eighth.2 {
                v += h.next(9000.0) * env(eighth.1, 0.001, if eighth.0 % 2 == 1 { 0.045 } else { 0.018 }) * 0.13 * drums;
            }
        }
        if station == 2 {
            // Rain on tape.
            v += h.next(3200.0) * 0.012;
        }
        out.push(v.tanh() * 0.9);
    }
    Pcm(out.into())
}

#[derive(Component)]
pub struct RadioSet;

/// What is on, and stations still being made, each on a thread of its own.
#[derive(Default)]
pub struct Tuner {
    on: u8,
    made: HashMap<u8, Handle<Pcm>>,
    making: Option<(u8, std::thread::JoinHandle<Pcm>)>,
}

/// Plays whatever the pocket radio is set to.
pub fn radio(
    mut commands: Commands,
    player: Res<Player>,
    settings: Res<Settings>,
    screen: Res<State<crate::session::Screen>>,
    mut pcm: ResMut<Assets<Pcm>>,
    mut tuner: Local<Tuner>,
    old: Query<Entity, With<RadioSet>>,
    mut sinks: Query<&mut AudioSink, With<RadioSet>>,
) {
    let want = if *screen.get() == crate::session::Screen::Playing { player.sim.radio } else { 0 };
    let volume = Volume::Linear(settings.audio.master * settings.audio.radio);
    for mut s in &mut sinks {
        s.set_volume(volume);
    }
    if tuner.on == want {
        return;
    }
    if tuner.making.as_ref().is_some_and(|m| m.1.is_finished())
        && let Some((n, job)) = tuner.making.take()
        && let Ok(track) = job.join()
    {
        tuner.made.insert(n, pcm.add(track));
    }
    if want > 0 && !tuner.made.contains_key(&want) {
        if tuner.making.is_none() {
            tuner.making = Some((want, std::thread::spawn(move || compose(want))));
        }
        return;
    }
    tuner.on = want;
    for e in &old {
        commands.entity(e).try_despawn();
    }
    if let Some(h) = tuner.made.get(&want) {
        commands.spawn((RadioSet, AudioPlayer(h.clone()), PlaybackSettings { mode: PlaybackMode::Loop, volume, ..default() }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_audible_finite_and_end_quietly() {
        for s in Sfx::ALL {
            let d = synth(s).0;
            let peak = d.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(d.iter().all(|v| v.is_finite()) && (0.05..=1.0).contains(&peak), "{s:?} peak {peak}");
            assert!(d.last().unwrap().abs() < 0.01, "{s:?} ends with a click");
        }
    }

    /// Share of a sound's energy after `t` seconds, and how fast it wiggles.
    fn shape(s: Sfx, t: f32) -> (f32, f32) {
        let d = synth(s).0;
        let all: f32 = d.iter().map(|v| v * v).sum();
        let late: f32 = d.iter().skip((t * RATE as f32) as usize).map(|v| v * v).sum();
        let turns = d.windows(2).filter(|w| w[0].signum() != w[1].signum()).count() as f32 / (d.len() as f32 / RATE as f32) / 2.0;
        (late / all, turns)
    }

    #[test]
    fn the_two_vaults_cannot_be_mistaken() {
        // Hands down and a thump; or a slap that is over at once and a long rush.
        let ((plant, low), (sweep, high)) = (shape(Sfx::Plant, 0.07), shape(Sfx::Sweep, 0.07));
        println!("plant: {:.0}% after 70 ms at {low:.0} Hz, sweep: {:.0}% at {high:.0} Hz", plant * 100.0, sweep * 100.0);
        assert!(sweep > plant * 2.0 && high > low * 1.6);
    }

    #[test]
    fn steps_tell_what_is_underfoot() {
        let hz: Vec<f32> = (0..4).map(|f| shape(Sfx::Step(f * 3), 0.0).1).collect();
        println!("stone {:.0}, metal {:.0}, glass {:.0}, soft {:.0} Hz", hz[0], hz[1], hz[2], hz[3]);
        assert!([0, 1, 3].iter().all(|k| hz[2] > hz[*k] * 1.8), "glass is the brightest");
        // Grass takes the edge off: no knock at the start.
        let knock = |k: u8| synth(Sfx::Step(k)).0.iter().take(RATE as usize / 250).fold(0f32, |m, v| m.max(v.abs()));
        assert!(knock(9) < knock(0) * 0.8, "{} {}", knock(9), knock(0));
        // Metal rings on.
        assert!(shape(Sfx::Step(3), 0.05).0 > shape(Sfx::Step(0), 0.05).0 * 1.5);
        // And the city has all of them where they belong.
        let city = shared::city::City::generate(shared::DEFAULT_SEED);
        let (floor, world) = (Floor::new(&city), city.world());
        let mut met = [0; 4];
        for s in city.solids.iter().filter(|s| s.collides() && s.rot == Quat::IDENTITY && s.half.x > 0.6 && s.half.z > 0.6) {
            let mut p = PlayerSim::new(s.center + Vec3::Y * (s.half.y + 0.01), 0.0);
            p.grounded = true;
            met[floor.under(&p, &world) as usize] += 1;
        }
        println!("{met:?}");
        assert!(met.iter().all(|n| *n > 20), "{met:?}");
    }

    #[test]
    fn four_stations_that_differ_and_never_clip() {
        let made: Vec<Pcm> = std::thread::scope(|s| {
            let jobs: Vec<_> = (1..=STATIONS).map(|n| s.spawn(move || compose(n))).collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        for (i, a) in made.iter().enumerate() {
            let peak = a.0.iter().fold(0f32, |m, v| m.max(v.abs()));
            let loud = (a.0.iter().map(|v| v * v).sum::<f32>() / a.0.len() as f32).sqrt();
            println!("{:<14} {:.1} s, peak {peak:.2}, level {loud:.3}", STATION[i], a.0.len() as f32 / RATE as f32);
            assert!(a.0.iter().all(|v| v.is_finite()) && peak < 0.95 && (0.03..0.4).contains(&loud), "{} peak {peak} level {loud}", STATION[i]);
            assert!(made[i + 1..].iter().all(|b| b.0.len() != a.0.len()));
        }
    }

    #[test]
    fn every_sound_used_in_the_game_is_made() {
        let made: Vec<String> = Sfx::ALL.iter().map(|s| format!("{s:?}")).collect();
        let sources = [
            include_str!("audio.rs"), include_str!("menu.rs"), include_str!("loadout_ui.rs"), include_str!("player.rs"), include_str!("session.rs"),
            include_str!("stash.rs"), include_str!("trials.rs"), include_str!("weather.rs"),
        ];
        for text in sources {
            for name in text.split("Sfx::").skip(1).map(|t| t.split(|c: char| !c.is_alphanumeric()).next().unwrap()) {
                if name.is_empty() || name == "ALL" || name == "Step" || name == "Crunch" || name == "WetStep" || name == "PuddleSplash" {
                    continue;
                }
                assert!(made.iter().any(|m| m == name), "Sfx::{name} is used but never synthesised");
            }
        }
    }

    #[test]
    fn loops_join_without_a_step() {
        let d = looped(1.0, 9, |_, h| h.next(500.0)).0;
        let inside = d.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!((d[0] - d[d.len() - 1]).abs() <= inside * 1.5);
    }
}
