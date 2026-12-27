//! All sound is synthesised here at startup: short one-shots plus three loops
//! whose volume and pitch follow the player's speed.

use crate::settings::Settings;
use crate::player::Player;
use crate::trials::{Cue, Trials};
use bevy::audio::{AddAudioSource, AudioSinkPlayback, ChannelCount, Decodable, PlaybackMode, SampleRate, Source, Volume};
use bevy::prelude::*;
use shared::movement::*;
use shared::rng::Rng;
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
}

impl Sfx {
    const ALL: [Sfx; 28] = {
        use Sfx::*;
        [
            Step(0), Step(1), Step(2), Step(3), Jump, Boost, Dash, Clean, Vault, Land, Slam, Roll, Pad, Kick, Grab, Hook, Mag, Wing, Miss, Zip, Ring, Start,
            Finish, Bag, Respawn, Click, Heart, Stim,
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
        _ => 7,
    });
    match s {
        Sfx::Step(k) => {
            let (cut, pitch) = (1500.0 + k as f32 * 260.0, 88.0 + k as f32 * 9.0);
            render(0.11, move |t| h.next(cut) * env(t, 0.002, 0.022) * 0.55 + tone(t, pitch * (1.0 - t * 2.0)) * env(t, 0.002, 0.025) * 0.55)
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
        Sfx::Land => render(0.24, move |t| tone(t, 95.0 - 150.0 * t) * env(t, 0.003, 0.05) * 0.95 + h.next(800.0) * env(t, 0.002, 0.04) * 0.6),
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
        Sfx::Click => render(0.05, move |t| tone(t, 1250.0) * env(t, 0.001, 0.009) * 0.35),
    }
}

pub struct AudioFx;

impl Plugin for AudioFx {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Pcm>().add_systems(Startup, setup);
    }
}

fn setup(mut commands: Commands, mut pcm: ResMut<Assets<Pcm>>) {
    commands.insert_resource(Sounds(Sfx::ALL.into_iter().map(|s| (s, pcm.add(synth(s)))).collect()));
    let loops = [
        (Loop::Wind, looped(5.0, 1, |t, h| h.next(520.0 + 160.0 * (t * 1.9).sin()) * (0.8 + 0.2 * (t * 0.7 * TAU / 5.0).sin()))),
        (Loop::Scrape, looped(2.0, 2, |t, h| h.next(2300.0) * (0.7 + 0.3 * (t * 61.0).sin()) * 0.7)),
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

pub fn react(mut commands: Commands, sounds: Res<Sounds>, player: Res<Player>, mut trials: ResMut<Trials>, settings: Res<Settings>, mut n: Local<u32>) {
    let v = settings.audio.master * settings.audio.sfx;
    let mut out = |s: Sfx, vol: f32, speed: f32| play(&mut commands, &sounds, s, vol * v, speed);
    for e in &player.events {
        *n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let vary = 0.94 + (*n >> 16 & 0xFF) as f32 / 255.0 * 0.12;
        match e {
            MoveEvent::Step => out(Sfx::Step((*n >> 20 & 3) as u8), 0.32 + player.sim.speed() * 0.012, vary),
            MoveEvent::Jump => out(Sfx::Jump, 0.5, vary),
            MoveEvent::Land { impact } => out(Sfx::Land, (impact * 0.055).clamp(0.15, 0.9), vary),
            MoveEvent::HardLanding { .. } => out(Sfx::Slam, 1.0, 1.0),
            MoveEvent::MatLanding => out(Sfx::Slam, 0.55, 1.35),
            MoveEvent::Died => out(Sfx::Slam, 1.0, 0.75),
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
            MoveEvent::Blink { .. } => {
                out(Sfx::Zip, 0.8, 0.6);
                out(Sfx::Clean, 0.45, 1.4);
            }
            MoveEvent::SpringSet(_) => out(Sfx::Grab, 0.6, 1.5),
            MoveEvent::Powergrip(on) => out(Sfx::Grab, 0.6, if *on { 1.3 } else { 0.8 }),
            MoveEvent::HookFired(_) => out(Sfx::Hook, 0.7, vary),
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
                Trick::HighJump | Trick::SlideJump => out(Sfx::Jump, 0.7, vary * 1.12),
                Trick::Failboost => out(Sfx::Kick, 0.4, 0.8),
                // Boosts climb in pitch as the combo grows.
                Trick::Wcb | Trick::DoubleWcb => out(Sfx::Boost, 0.85, 1.05 + player.sim.flow.tier as f32 * 0.05),
                Trick::Vault => out(Sfx::Vault, 0.6, vary),
                Trick::SpeedVault => out(Sfx::Vault, 0.7, vary * 1.12),
                Trick::MonkeyHop => {
                    out(Sfx::Vault, 0.7, vary);
                    out(Sfx::Jump, 0.6, 1.25);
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
                Trick::Slide => out(Sfx::Roll, 0.4, 1.35),
                Trick::Roll => out(Sfx::Roll, 0.85, vary),
                Trick::Springboard | Trick::SpringPad => out(Sfx::Pad, 0.75, 1.0),
                Trick::Wingsuit | Trick::WingVault => out(Sfx::Wing, 0.75, vary),
                Trick::WingDash => {
                    out(Sfx::Wing, 0.7, 1.1);
                    out(Sfx::Dash, 0.7, 1.0);
                }
                // These make their own noise.
                Trick::Pulse | Trick::Reset | Trick::JetJump | Trick::Blink => {}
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
                Trick::GlideBoost => {
                    out(Sfx::Wing, 0.8, 1.2);
                    out(Sfx::Dash, 0.5, 1.15);
                }
                // The shot itself makes the noise.
                Trick::Grapple => {}
            },
        }
    }
    for c in trials.cues.drain(..) {
        match c {
            Cue::Start => out(Sfx::Start, 0.8, 1.0),
            Cue::Split(d) => out(Sfx::Ring, 0.8, if d.is_some_and(|d| d < 0.0) { 1.12 } else { 1.0 }),
            Cue::Finish { best } => out(Sfx::Finish, 0.9, if best { 1.0 } else { 0.84 }),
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
    let Some(used) = player.sim.stim_used(&player.tune) else { return };
    let rate = 1.2 + 2.0 * used * used;
    if pulse.0 > 1.0 / rate {
        pulse.0 = 0.0;
        play(&mut commands, &sounds, Sfx::Heart, settings.audio.master * settings.audio.sfx * (0.35 + 0.65 * used), 1.0 + 0.25 * used);
    }
}

pub fn loops(player: Res<Player>, settings: Res<Settings>, mut q: Query<(&Loop, &mut AudioSink)>, mut level: Local<[f32; 3]>, time: Res<Time>) {
    let p = &player.sim;
    let v = p.vel.length();
    let ease = 1.0 - (-9.0 * time.delta_secs()).exp();
    for (kind, mut sink) in &mut q {
        let (want, speed) = match kind {
            Loop::Wind => (((v - 5.0) / 26.0).clamp(0.0, 1.0).powf(1.35) * 0.95 + 0.025, 0.75 + (v / 34.0).min(1.2) * 0.8),
            Loop::Scrape => {
                let on = p.state == MoveState::Slide || p.state.is_wallrun();
                (if on { 0.10 + v * 0.008 } else { 0.0 }, 0.7 + v * 0.025)
            }
            Loop::Cable => (if p.state == MoveState::Zipline { 0.32 } else { 0.0 }, 0.6 + v * 0.032),
        };
        let l = &mut level[*kind as usize];
        *l += (want - *l) * ease;
        let gain = if *kind == Loop::Wind { settings.audio.wind } else { settings.audio.sfx };
        sink.set_volume(Volume::Linear(*l * settings.audio.master * gain));
        sink.set_speed(speed.clamp(0.4, 2.2));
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

    #[test]
    fn every_sound_used_in_the_game_is_made() {
        let made: Vec<String> = Sfx::ALL.iter().map(|s| format!("{s:?}")).collect();
        let sources = [
            include_str!("audio.rs"), include_str!("menu.rs"), include_str!("loadout_ui.rs"), include_str!("player.rs"), include_str!("session.rs"),
            include_str!("stash.rs"), include_str!("trials.rs"),
        ];
        for text in sources {
            for name in text.split("Sfx::").skip(1).map(|t| t.split(|c: char| !c.is_alphanumeric()).next().unwrap()) {
                if name.is_empty() || name == "ALL" || name == "Step" {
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
