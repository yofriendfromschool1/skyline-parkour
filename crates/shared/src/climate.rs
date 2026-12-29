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

/// Real-world solar elevation and azimuth for local solar `hour`, latitude `lat_deg`
/// (clamped to `[-85, 85]`), and `day_of_year` (`1..=366`).
pub fn sun_at_geo(hour: f32, lat_deg: f32, day_of_year: u16) -> (f32, f32) {
    let lat = lat_deg.clamp(-85.0, 85.0).to_radians();
    let doy = day_of_year.clamp(1, 366) as f32;
    let decl = (23.44f32 * (std::f32::consts::TAU * (284.0 + doy) / 365.0).sin()).to_radians();
    let ha = ((hour.rem_euclid(24.0) - 12.0) * 15.0).to_radians();
    let sin_alt = (lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos()).clamp(-1.0, 1.0);
    let alt = sin_alt.asin();
    let cos_alt = alt.cos().max(1e-4);
    let cos_az = ((decl.sin() - sin_alt * lat.sin()) / (cos_alt * lat.cos().max(1e-4))).clamp(-1.0, 1.0);
    let mut az = cos_az.acos();
    if ha > 0.0 {
        az = std::f32::consts::TAU - az;
    }
    // Map North-CW azimuth smoothly into Skyline's +Z -> +X convention.
    (alt, az)
}

/// Map a WMO weather interpretation code (Open-Meteo `weather_code`) to Skyline's [`Weather`].
pub fn map_wmo_weather(code: u16) -> Weather {
    match code {
        0 | 1 => Weather::Clear,
        2 | 3 | 45 | 48 => Weather::Overcast,
        51 | 53 | 55 | 56 | 57 | 61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => Weather::Rain,
        71 | 73 | 75 | 77 | 85 | 86 => Weather::Snow,
        95 | 96 | 99 => Weather::Storm,
        _ => Weather::Clear,
    }
}

/// Orient shoe footprints strictly from the runner's actual body/foot facing yaw
/// (never velocity direction), so strafing left/right or walking backward keeps toes
/// pointing straight ahead.
pub fn footprint_facing_yaw(body_yaw: f32, body_spin: f32) -> f32 {
    (body_yaw + body_spin).rem_euclid(std::f32::consts::TAU)
}

/// The same for the moon.
pub fn moon_at(hour: f32) -> (f32, f32) {
    let h = (hour + 12.0).rem_euclid(24.0) - 12.0;
    let night = (h + 4.9) / 11.6;
    ((std::f32::consts::PI * night).sin().max(-0.4) * 41f32.to_radians(), (120.0 + h * 9.0).to_radians())
}

// --- surface weather queries & bounded footprint decal pool -------------------------

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic integer-grid corner hash matching `outdoor.wesl::corner` bit-for-bit.
fn noise_corner(px: i32, pz: i32) -> f32 {
    let mut vx = (px as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let mut vz = (pz as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    vx = vx.wrapping_add(vz.wrapping_mul(1_664_525));
    vz = vz.wrapping_add(vx.wrapping_mul(1_664_525));
    vx ^= vx >> 16;
    vz ^= vz >> 16;
    vx = vx.wrapping_add(vz.wrapping_mul(1_664_525));
    ((vx ^ (vx >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// 2D value noise matching `outdoor.wesl::value_noise` bit-for-bit.
pub fn ground_value_noise(p: glam::Vec2) -> f32 {
    let ix = p.x.floor() as i32;
    let iz = p.y.floor() as i32;
    let fx = p.x - ix as f32;
    let fz = p.y - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = noise_corner(ix, iz);
    let b = noise_corner(ix + 1, iz);
    let c = noise_corner(ix, iz + 1);
    let d = noise_corner(ix + 1, iz + 1);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

/// Standing water puddle film thickness in `[0, 1]` at world `xz` for surface wetness `wet`,
/// matching `ground.wesl::soaked` so splash SFX/VFX trigger exactly where puddles appear.
pub fn puddle_depth(xz: glam::Vec2, wet: f32) -> f32 {
    if wet <= 0.001 {
        return 0.0;
    }
    let dip = ground_value_noise(xz * 0.33 + glam::Vec2::splat(5.0)) * 0.6
        + ground_value_noise(xz * 1.15 + glam::Vec2::splat(41.0)) * 0.4;
    smoothstep(0.62 - 0.34 * wet, 0.78 - 0.30 * wet, dip)
}

/// Snow accumulation coverage in `[0, 1]` at world `xz` for snow depth `white`,
/// matching `ground.wesl::soaked`.
pub fn snow_cover(xz: glam::Vec2, white: f32) -> f32 {
    if white <= 0.001 {
        return 0.0;
    }
    let drift = ground_value_noise(xz * 0.21 + glam::Vec2::splat(3.0)) * 0.55
        + ground_value_noise(xz * 0.93) * 0.30
        + ground_value_noise(xz * 6.1) * 0.15;
    smoothstep(0.86 - 0.90 * white, 1.02 - 0.72 * white, drift + 0.10)
}

/// Fixed maximum size of the footprint decal ring buffer (zero leak guarantee).
pub const FOOTPRINT_CAP: usize = 160;
/// Duration (seconds) a snow footprint remains visible before fading completely.
pub const SNOW_PRINT_LIFE: f32 = 22.0;
/// Duration (seconds) a damp wet footprint remains visible after leaving a puddle.
pub const WET_PRINT_LIFE: f32 = 6.5;
/// Number of trailing damp footsteps left after stepping out of a rain puddle.
pub const WET_TRAIL_STEPS: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootprintKind {
    Snow,
    Wet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub pos: glam::Vec3,
    pub yaw: f32,
    pub right_foot: bool,
    pub kind: FootprintKind,
    pub age: f32,
    pub max_age: f32,
}

impl Footprint {
    /// Current opacity in `[0, 1]`: crisp when fresh, fading smoothly in the final 45%.
    pub fn opacity(&self) -> f32 {
        if self.max_age <= 0.0 || self.age >= self.max_age {
            return 0.0;
        }
        let u = (self.age / self.max_age).clamp(0.0, 1.0);
        if u < 0.55 { 1.0 } else { 1.0 - smoothstep(0.55, 1.0, u) }
    }
}

/// Bounded fixed-capacity ring buffer for left/right alternating shoe footprints.
#[derive(Clone, Debug)]
pub struct FootprintPool {
    slots: Vec<Option<Footprint>>,
    cursor: usize,
    next_right: bool,
    wet_steps_left: u8,
}

impl Default for FootprintPool {
    fn default() -> Self {
        Self::new()
    }
}

impl FootprintPool {
    pub fn new() -> Self {
        Self {
            slots: vec![None; FOOTPRINT_CAP],
            cursor: 0,
            next_right: false,
            wet_steps_left: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn slots(&self) -> &[Option<Footprint>] {
        &self.slots
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn wet_steps_remaining(&self) -> u8 {
        self.wet_steps_left
    }

    /// Stamp a footprint on a step event if snow or puddle/wet-trail conditions apply.
    /// Returns the overwritten ring-buffer slot index and the newly stamped footprint.
    pub fn stamp_step(
        &mut self,
        feet: glam::Vec3,
        facing_yaw: f32,
        air: Air,
        outdoors: bool,
    ) -> Option<(usize, Footprint)> {
        let wetness = air.wet.max(air.rain);
        let in_puddle = outdoors && wetness > 0.10 && puddle_depth(glam::Vec2::new(feet.x, feet.z), wetness) > 0.20;
        let on_snow = outdoors && (air.white > 0.12 || air.snow > 0.10);

        let kind = if on_snow {
            self.wet_steps_left = 0;
            Some((FootprintKind::Snow, SNOW_PRINT_LIFE))
        } else if in_puddle {
            self.wet_steps_left = WET_TRAIL_STEPS;
            Some((FootprintKind::Wet, WET_PRINT_LIFE))
        } else if outdoors && wetness > 0.25 {
            self.wet_steps_left = self.wet_steps_left.max(WET_TRAIL_STEPS / 2);
            Some((FootprintKind::Wet, WET_PRINT_LIFE))
        } else if self.wet_steps_left > 0 {
            self.wet_steps_left -= 1;
            Some((FootprintKind::Wet, WET_PRINT_LIFE))
        } else {
            None
        }?;

        let right_foot = self.next_right;
        self.next_right = !self.next_right;
        // Lateral stride offset (~13.5 cm left/right of center along body facing right axis).
        let (sin, cos) = facing_yaw.sin_cos();
        let right = glam::Vec3::new(cos, 0.0, -sin);
        let side = if right_foot { 0.135 } else { -0.135 };
        let fp = Footprint {
            pos: feet + right * side,
            yaw: facing_yaw,
            right_foot,
            kind: kind.0,
            age: 0.0,
            max_age: kind.1,
        };
        let slot = self.cursor;
        self.slots[slot] = Some(fp);
        self.cursor = (self.cursor + 1) % FOOTPRINT_CAP;
        Some((slot, fp))
    }

    /// Advance ages and clear expired decals without changing buffer capacity.
    pub fn tick(&mut self, dt: f32) {
        for slot in &mut self.slots {
            if let Some(fp) = slot {
                fp.age += dt;
                if fp.age >= fp.max_age {
                    *slot = None;
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.slots.fill(None);
        self.cursor = 0;
        self.wet_steps_left = 0;
    }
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
