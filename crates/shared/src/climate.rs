//! Hour and weather of a room: chosen by somebody, kept by the server, and worked out by
//! everybody alone from the clock of the world.
//!
//! Like the traffic nothing of it is sent but the choice itself. Even which weather comes
//! next, and when lightning strikes and where, follows from the seed and the clock.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weather {
    #[default]
    Clear,
    Overcast,
    Rain,
    Storm,
    Snow,
    /// One after another, as it comes.
    Dynamic,
}

impl Weather {
    pub const ALL: [Self; 6] = [Self::Clear, Self::Overcast, Self::Rain, Self::Storm, Self::Snow, Self::Dynamic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Overcast => "Overcast / Fog",
            Self::Rain => "Rain",
            Self::Storm => "Thunderstorm",
            Self::Snow => "Snow",
            Self::Dynamic => "Dynamic Weather",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(Self::ALL.iter().position(|w| *w == self).unwrap_or(0) + 1) % Self::ALL.len()]
    }
}

/// Hours with a name.
pub const HOURS: [(&str, f32); 4] = [("Dawn", 6.6), ("Day", 13.0), ("Golden Sunset", 18.95), ("Midnight", 0.0)];

/// What somebody chose, and when.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// The hour it was when this was chosen, 0 to 24.
    pub hour: f32,
    /// Minutes a whole day takes from then on. Nothing: the hour stays.
    pub cycle: Option<f32>,
    pub weather: Weather,
}

impl Default for Choice {
    fn default() -> Self {
        Self { hour: 13.0, cycle: None, weather: Weather::Clear }
    }
}

impl Choice {
    /// Whatever comes over the network, made sense of.
    pub fn sane(self) -> Self {
        let hour = if self.hour.is_finite() { self.hour.rem_euclid(24.0) } else { 13.0 };
        Self { hour, cycle: self.cycle.filter(|c| c.is_finite()).map(|c| c.clamp(1.0, 240.0)), ..self }
    }
}

/// A choice in effect: what was before it goes on fading for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Climate {
    pub now: Choice,
    /// World clock, seconds, when it was made.
    pub since: f64,
    pub before: Choice,
    pub before_since: f64,
}

/// Seconds one weather takes to become another, chosen or by itself.
const CHANGE: f32 = 9.0;
const DRIFT: f32 = 26.0;
/// Seconds each weather lasts when they follow one another.
const SPELL: f64 = 120.0;

/// Sky and air at a moment. All shares from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// How much of the sky clouds cover beyond the usual, and how dark they are.
    pub cover: f32,
    pub gloom: f32,
    /// How near the city fades into haze.
    pub fog: f32,
    /// Falling now.
    pub rain: f32,
    pub snow: f32,
    /// Lying: water on the ground, and snow. They come and go later than what falls.
    pub wet: f32,
    pub white: f32,
    pub wind: f32,
    /// Lightning about.
    pub storm: f32,
}

impl Air {
    fn of(w: Weather) -> Self {
        match w {
            Weather::Clear | Weather::Dynamic => Self { wind: 0.25, ..Self::default() },
            Weather::Overcast => Self { cover: 0.95, gloom: 0.35, fog: 0.85, wind: 0.2, ..Self::default() },
            Weather::Rain => Self { cover: 1.0, gloom: 0.55, fog: 0.5, rain: 0.7, wet: 1.0, wind: 0.5, ..Self::default() },
            Weather::Storm => Self { cover: 1.0, gloom: 1.0, fog: 0.45, rain: 1.0, wet: 1.0, wind: 1.0, storm: 1.0, ..Self::default() },
            Weather::Snow => Self { cover: 0.9, gloom: 0.12, fog: 0.62, snow: 1.0, white: 1.0, wind: 0.4, ..Self::default() },
        }
    }

    fn mix(self, o: Self, k: f32) -> Self {
        let m = |a: f32, b: f32, k: f32| a + (b - a) * k.clamp(0.0, 1.0);
        // Clouds gather before anything falls, and the ground follows what falls.
        let (early, late) = ((k * 1.7).min(1.0), ((k - 0.35) / 0.65).max(0.0));
        let falls = |a: f32, b: f32| if b > a { m(a, b, late) } else { m(a, b, early) };
        Self {
            cover: if o.cover > self.cover { m(self.cover, o.cover, early) } else { m(self.cover, o.cover, late) },
            gloom: m(self.gloom, o.gloom, k),
            fog: m(self.fog, o.fog, k),
            rain: falls(self.rain, o.rain),
            snow: falls(self.snow, o.snow),
            wet: m(self.wet, o.wet, (k - 0.55) / 0.45),
            white: m(self.white, o.white, (k - 0.55) / 0.45),
            wind: m(self.wind, o.wind, k),
            storm: falls(self.storm, o.storm),
        }
    }
}

/// A stroke of lightning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    /// World clock, seconds.
    pub at: f64,
    /// Which way, radians, and how far, metres.
    pub bearing: f32,
    pub far: f32,
    /// To shape it by.
    pub seed: u32,
}

impl Strike {
    /// When its thunder is heard: sound takes its time.
    pub fn heard(&self) -> f64 {
        self.at + self.far as f64 / 340.0
    }

    /// How bright the sky is from it, `t` seconds after: a few flickers and an afterglow.
    pub fn glare(&self, t: f32) -> f32 {
        if !(0.0..0.9).contains(&t) {
            return 0.0;
        }
        let mut r = Rng::new(self.seed as u64);
        let mut v = (-t * 7.0).exp() * 0.35;
        for k in 0..3 {
            let at = k as f32 * r.range(0.07, 0.16);
            if t >= at {
                v += (-(t - at) * 26.0).exp() * [1.0, 0.7, 0.45][k];
            }
        }
        v * (1.35 - self.far / 2600.0).clamp(0.35, 1.0)
    }
}

/// Seconds between two chances for a stroke.
const BEAT: f64 = 2.5;

fn hash(seed: u64, n: i64, salt: u64) -> Rng {
    Rng::new(seed ^ (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93))
}

impl Climate {
    /// Somebody chose something else.
    pub fn choose(&mut self, new: Choice, clock: f64) {
        *self = Self { now: new.sane(), since: clock, before: self.now, before_since: self.since };
    }

    /// Hour of the day, 0 to 24.
    pub fn hour(&self, clock: f64) -> f32 {
        Self::hour_of(&self.now, self.since, clock)
    }

    fn hour_of(c: &Choice, since: f64, clock: f64) -> f32 {
        let gone = c.cycle.map_or(0.0, |m| (clock - since).max(0.0) / (m as f64 * 60.0) * 24.0);
        ((c.hour as f64 + gone).rem_euclid(24.0)) as f32
    }

    /// Which weather follows which, on its own.
    fn spell(seed: u64, n: i64) -> Weather {
        if n <= 0 {
            return Weather::Clear;
        }
        // Fair and foul take turns, so that it is never the same twice.
        let fair = [Weather::Clear, Weather::Clear, Weather::Snow];
        let foul = [Weather::Overcast, Weather::Rain, Weather::Storm];
        (if n % 2 == 0 { fair } else { foul })[hash(seed, n, 1).below(3)]
    }

    fn air_of(c: &Choice, since: f64, seed: u64, clock: f64) -> Air {
        if c.weather != Weather::Dynamic {
            return Air::of(c.weather);
        }
        let at = (clock - since).max(0.0) / SPELL;
        let n = at.floor() as i64;
        let k = ((at - n as f64) * SPELL) as f32 / DRIFT;
        Air::of(Self::spell(seed, n - 1)).mix(Air::of(Self::spell(seed, n)), k)
    }

    pub fn air(&self, seed: u64, clock: f64) -> Air {
        let now = Self::air_of(&self.now, self.since, seed, clock);
        let k = (clock - self.since) as f32 / CHANGE;
        // Two rooms with nothing chosen yet have nothing to fade from.
        if k >= 1.0 || self.since == 0.0 { now } else { Self::air_of(&self.before, self.before_since, seed, clock).mix(now, k) }
    }

    /// Name of what it is just now.
    pub fn weather(&self, seed: u64, clock: f64) -> Weather {
        match self.now.weather {
            Weather::Dynamic => Self::spell(seed, ((clock - self.since).max(0.0) / SPELL).floor() as i64),
            w => w,
        }
    }

    /// Strokes of lightning between two moments, the first of them included.
    pub fn strikes(&self, seed: u64, from: f64, to: f64) -> Vec<Strike> {
        let mut out = Vec::new();
        let mut n = (from / BEAT).floor() as i64;
        while (n as f64) * BEAT < to {
            let mut r = hash(seed, n, 3);
            let at = (n as f64 + r.f() as f64 * 0.9) * BEAT;
            let s = Strike { at, bearing: r.range(0.0, std::f32::consts::TAU), far: 260.0 + 1700.0 * r.f().powf(1.4), seed: r.next_u64() as u32 };
            if (from..to).contains(&at) && r.f() < 0.42 * self.air(seed, at).storm {
                out.push(s);
            }
            n += 1;
        }
        out
    }
}

/// How high the sun stands at an hour, and which way: radians above the horizon and round
/// from +z toward +x. Below the horizon it is night, and the moon's turn.
pub fn sun_at(hour: f32) -> (f32, f32) {
    let day = (hour - 5.9) / 13.7;
    let up = if (0.0..=1.0).contains(&day) {
        (std::f32::consts::PI * day).sin() * 52.0
    } else {
        // Under the world, as far down as it was up.
        let night = (hour - 19.6).rem_euclid(24.0) / 10.3;
        -(std::f32::consts::PI * night).sin() * 48.0
    };
    (up.to_radians(), (148.0 + (hour - 13.0) * 10.0).to_radians())
}

/// The same for the moon.
pub fn moon_at(hour: f32) -> (f32, f32) {
    let h = (hour + 12.0).rem_euclid(24.0) - 12.0;
    let night = (h + 4.9) / 11.6;
    ((std::f32::consts::PI * night).sin().max(-0.4) * 41f32.to_radians(), (120.0 + h * 9.0).to_radians())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_goes_round_and_a_fixed_hour_stays() {
        let mut c = Climate::default();
        assert_eq!((c.hour(0.0), c.hour(99_999.0)), (13.0, 13.0));
        c.choose(Choice { hour: 6.0, cycle: Some(12.0), weather: Weather::Clear }, 100.0);
        assert!((c.hour(100.0) - 6.0).abs() < 1e-3 && (c.hour(100.0 + 360.0) - 18.0).abs() < 1e-3 && (c.hour(100.0 + 720.0) - 6.0).abs() < 1e-3);
        // The sun is up by day, down at night, and never jumps.
        assert!(sun_at(13.0).0 > 0.7 && sun_at(0.0).0 < -0.5 && moon_at(0.0).0 > 0.5 && moon_at(13.0).0 < 0.0);
        let mut last = sun_at(0.0).0;
        for k in 1..=2400 {
            let up = sun_at(k as f32 * 0.01).0;
            assert!((up - last).abs() < 0.01, "at {} the sun jumps from {last} to {up}", k as f32 * 0.01);
            last = up;
        }
        // Golden light at the hour of that name.
        assert!((5.0..12.0).contains(&sun_at(HOURS[2].1).0.to_degrees()) && (5.0..14.0).contains(&sun_at(HOURS[0].1).0.to_degrees()));
    }

    #[test]
    fn weather_changes_smoothly_and_the_ground_follows() {
        let mut c = Climate::default();
        c.choose(Choice { weather: Weather::Rain, ..Default::default() }, 50.0);
        assert_eq!(c.air(1, 50.0), Air::of(Weather::Clear));
        let (mut cover, mut rain, mut wet) = (None, None, None);
        let mut last = c.air(1, 50.0);
        for k in 0..=1000 {
            let clock = 50.0 + k as f64 * 0.01;
            let a = c.air(1, clock);
            for (now, was) in [(a.cover, last.cover), (a.rain, last.rain), (a.wet, last.wet), (a.fog, last.fog)] {
                assert!((now - was).abs() < 0.01, "a step at {clock}");
            }
            for (v, at) in [(a.cover, &mut cover), (a.rain, &mut rain), (a.wet, &mut wet)] {
                if v > 0.3 && at.is_none() {
                    *at = Some(k);
                }
            }
            last = a;
        }
        assert!(cover < rain && rain <= wet && c.air(1, 70.0) == Air::of(Weather::Rain));
    }

    #[test]
    fn dynamic_weather_brings_everything_and_is_the_same_for_all() {
        let mut c = Climate::default();
        c.choose(Choice { weather: Weather::Dynamic, ..Default::default() }, 0.0);
        let mut seen = std::collections::HashSet::new();
        let mut last = c.air(9, 0.0);
        for k in 0..(4 * 3600 * 2) {
            let clock = k as f64 * 0.5;
            let a = c.air(9, clock);
            assert!((a.rain - last.rain).abs() < 0.08 && (a.cover - last.cover).abs() < 0.08, "a step at {clock}: {last:?} {a:?}");
            last = a;
            seen.insert(c.weather(9, clock));
        }
        assert_eq!(seen.len(), 5, "{seen:?}");
        let d = c;
        assert_eq!(c.air(9, 7777.7), d.air(9, 7777.7));
        // Every two minutes something else.
        assert!((0..60).all(|n| c.weather(9, n as f64 * SPELL + 1.0) != c.weather(9, (n + 1) as f64 * SPELL + 1.0)));
    }

    #[test]
    fn lightning_strikes_in_storms_only_and_thunder_comes_after() {
        let mut c = Climate::default();
        assert!(c.strikes(3, 0.0, 600.0).is_empty());
        c.choose(Choice { weather: Weather::Storm, ..Default::default() }, 100.0);
        let all = c.strikes(3, 120.0, 720.0);
        assert!((40..140).contains(&all.len()), "{} strokes in ten minutes", all.len());
        // Asked for bit by bit it is the same lightning.
        let bits: Vec<Strike> = (0..6000).flat_map(|k| c.strikes(3, 120.0 + k as f64 * 0.1, 120.0 + (k + 1) as f64 * 0.1)).collect();
        assert_eq!(bits, all);
        for s in &all {
            assert!((0.7..6.0).contains(&(s.heard() - s.at)) && s.glare(0.0) > 0.4 && s.glare(0.85) < 0.05 && s.glare(-0.1) == 0.0);
        }
    }

    #[test]
    fn nonsense_from_outside_is_made_sense_of() {
        let c = Choice { hour: f32::NAN, cycle: Some(-3.0), weather: Weather::Snow }.sane();
        assert_eq!(c, Choice { hour: 13.0, cycle: Some(1.0), weather: Weather::Snow });
        assert_eq!(Choice { hour: 25.5, cycle: Some(f32::INFINITY), ..c }.sane(), Choice { hour: 1.5, cycle: None, ..c });
    }
}
