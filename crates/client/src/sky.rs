//! Sun, moon, sky and fog, at any hour and in any weather.
//!
//! Three looks were made by hand, for day, for the golden hour and for night. How high the
//! sun stands says how much of each there is, and the weather greys, dims and wets what
//! comes out. That is worked out anew all the time; what is costly to follow, the light
//! of the sky as a picture, is painted in the background whenever it has changed enough.

use crate::city_view::{CityMaterials, CityRes, FacadeMaterial, Look, OutdoorMaterial, Scene, cue_color, neon_color};
use crate::clouds::Air as Light;
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::rays::{Able, RaysUniform, lighting};
use crate::room::Room;
use crate::settings::{Lighting, Settings};
use crate::args::Args;
use crate::skybox::{Daylight, Panorama, SkyLook, Use, sky_cubemap};
use crate::upscale::Lens;
use bevy::asset::RenderAssetUsages;
use bevy::camera::Exposure;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{Atmosphere, EnvironmentMapLight, FogVolume, GeneratedEnvironmentMapLight, NotShadowCaster, Skybox, SunDisk, VolumetricFog};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use shared::climate::{Air, moon_at, sun_at};
use std::sync::Arc;

/// How light becomes a picture: AgX. Bright colours pale toward white as they do on film,
/// and neither lamps nor the sunset run into a flat patch of one colour. By itself it is
/// soft; the grade on top gives it back its bite.
pub const TONE: Tonemapping = Tonemapping::AgX;

/// Contrast as a power around middle grey. The engine's own knob of that name takes the same
/// amount off everything dark, until one colour after the other is gone and a shadow is
/// pure blue; this one never takes all of anything.
fn bite(power: f32) -> ColorGradingSection {
    ColorGradingSection { gamma: 1.0 / power, gain: 0.18f32.powf(1.0 / power - 1.0), ..default() }
}

/// Everything about how the city looks at a moment.
#[derive(Clone, Copy)]
struct TimeOfDay {
    sky: SkyLook,
    /// Brightness of the painted sky, and of stars and city glow behind the atmosphere.
    sky_brightness: f32,
    backdrop: f32,
    env: f32,
    sun_color: Vec3,
    /// Sunlight on the ground without an atmosphere, and above it with one.
    sun_lux: f32,
    space_lux: f32,
    fog: Vec3,
    fog_sun: Vec4,
    /// Distance at which contrast is nearly gone.
    haze: f32,
    /// Street-level mist for light shafts: colour, density, and light gain.
    /// Bevy dims in-scattering by the volume's size, so a city-wide one needs a
    /// very low density and some gain to look like mist instead of smoke.
    mist: (Vec3, f32, f32),
    /// Water by the shore and at the horizon.
    sea: (Vec3, Vec3),
    /// The mirror image in glass and puddles: sky overhead, sky low down, the sun's
    /// glint, and the buildings opposite with the share of their lit windows.
    mirror: (Vec3, Vec3, f32, Vec3, f32),
    /// Haze along the horizon: colour and how thick.
    rim: (Vec3, f32),
    /// Grading: warmth, saturation, contrast.
    /// Warmth, colour after the curve, bite before it (see [`bite`]), and stops of exposure.
    grade: (f32, f32, f32, f32),
    windows: f32,
    /// Daylight reaching the rooms behind the glass.
    indoors: f32,
    neon: f32,
    /// Glow of the painted runner cues.
    cue: f32,
    bloom: f32,
    /// Light on the clouds: sun, open sky, light from the ground, air at the horizon.
    clouds: [Vec3; 4],
    /// Darkness of their shadows, and how much of the sky they cover.
    shade: f32,
    cover: f32,
    /// Street lamps, and what a car's lamps throw on the road.
    lamps: f32,
    beams: f32,
    /// How rays of the sky are weighed, how the eye gets used to the dark, beacons.
    open: f32,
    eyes: Vec3,
    beacon: f32,
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let x = ((v - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn grey(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

impl TimeOfDay {
    fn mix(&self, o: &Self, k: f32) -> Self {
        if k <= 0.0 {
            return *self;
        }
        let f = |a: f32, b: f32| lerp(a, b, k);
        let (a, b) = (&self.sky, &o.sky);
        Self {
            sky: SkyLook {
                zenith: a.zenith.lerp(b.zenith, k),
                horizon: a.horizon.lerp(b.horizon, k),
                below: a.below.lerp(b.below, k),
                sun_dir: a.sun_dir,
                sun: a.sun.lerp(b.sun, k),
                halo: a.halo.lerp(b.halo, k),
                cloud: a.cloud.lerp(b.cloud, k),
                cover: f(a.cover, b.cover),
                stars: f(a.stars, b.stars),
                city_glow: a.city_glow.lerp(b.city_glow, k),
            },
            sky_brightness: f(self.sky_brightness, o.sky_brightness),
            backdrop: f(self.backdrop, o.backdrop),
            env: f(self.env, o.env),
            sun_color: self.sun_color.lerp(o.sun_color, k),
            sun_lux: f(self.sun_lux, o.sun_lux),
            space_lux: f(self.space_lux, o.space_lux),
            fog: self.fog.lerp(o.fog, k),
            fog_sun: self.fog_sun.lerp(o.fog_sun, k),
            haze: f(self.haze, o.haze),
            mist: (self.mist.0.lerp(o.mist.0, k), f(self.mist.1, o.mist.1), f(self.mist.2, o.mist.2)),
            sea: (self.sea.0.lerp(o.sea.0, k), self.sea.1.lerp(o.sea.1, k)),
            mirror: (self.mirror.0.lerp(o.mirror.0, k), self.mirror.1.lerp(o.mirror.1, k), f(self.mirror.2, o.mirror.2), self.mirror.3.lerp(o.mirror.3, k), f(self.mirror.4, o.mirror.4)),
            rim: (self.rim.0.lerp(o.rim.0, k), f(self.rim.1, o.rim.1)),
            grade: (f(self.grade.0, o.grade.0), f(self.grade.1, o.grade.1), f(self.grade.2, o.grade.2), f(self.grade.3, o.grade.3)),
            windows: f(self.windows, o.windows),
            indoors: f(self.indoors, o.indoors),
            neon: f(self.neon, o.neon),
            cue: f(self.cue, o.cue),
            bloom: f(self.bloom, o.bloom),
            clouds: [0, 1, 2, 3].map(|i| self.clouds[i].lerp(o.clouds[i], k)),
            shade: f(self.shade, o.shade),
            cover: f(self.cover, o.cover),
            lamps: f(self.lamps, o.lamps),
            beams: f(self.beams, o.beams),
            open: f(self.open, o.open),
            eyes: self.eyes.lerp(o.eyes, k),
            beacon: f(self.beacon, o.beacon),
        }
    }

    /// The look at an hour in this air. What is above the horizon, sun or moon, gives the
    /// light; between them there is a moment without either.
    fn at(hour: f32, air: &Air) -> Self {
        let (up, round) = sun_at(hour);
        let high = up.to_degrees();
        let night = 1.0 - smooth(-8.0, 2.5, high);
        let day = smooth(11.0, 27.0, high);
        let mut t = preset(1).mix(&preset(0), day).mix(&preset(2), night);
        // The morning is cooler than the evening.
        if hour < 12.0 {
            let k = (1.0 - day) * (1.0 - night) * 0.55;
            let cool = Vec3::new(0.94, 1.06, 1.42);
            for c in [&mut t.sky.horizon, &mut t.fog, &mut t.sea.1, &mut t.rim.0, &mut t.mirror.1, &mut t.clouds[3]] {
                *c *= Vec3::ONE.lerp(cool, k);
            }
        }
        // While the sun goes down the red sinks to the horizon and blue takes over above.
        let sunk = smooth(4.0, -3.5, high) * smooth(-17.0, -9.5, high);
        let low = smooth(-9.0, -1.0, high);
        t.sky.horizon = t.sky.horizon.lerp(Vec3::new(0.115, 0.120, 0.265).lerp(Vec3::new(0.62, 0.38, 0.36), low), sunk);
        t.sky.zenith = t.sky.zenith.lerp(Vec3::new(0.022, 0.044, 0.150).lerp(Vec3::new(0.052, 0.110, 0.350), low), sunk);
        t.sky_brightness = lerp(t.sky_brightness, 2100.0, sunk);
        t.fog = t.fog.lerp(Vec3::new(0.115, 0.085, 0.170), sunk * 0.7);
        t.env *= 1.0 - 0.45 * sunk * (1.0 - night);
        let dir = |up: f32, round: f32| Vec3::new(round.sin() * up.cos(), up.sin(), round.cos() * up.cos());
        // Lamps and windows come on at dusk by themselves, and in a storm.
        let dusk = (1.0 - smooth(-3.0, 9.0, high)).max(air.gloom * 0.8);
        t.lamps = 1200.0 * dusk;
        t.beams = 0.24 * dusk.max(air.rain * 0.5).max(air.fog * 0.4);
        if high > -9.0 {
            // Below the horizon it lights no wall any more, but the air above the city goes
            // on glowing for a good while: that is dusk.
            t.sky.sun_dir = dir(up, round);
            (t.sun_lux, t.space_lux) = (t.sun_lux * smooth(-1.6, 5.5, high), t.space_lux.max(9_000.0) * smooth(-4.6, -0.4, high));
            t.clouds[0] *= smooth(-6.0, 4.0, high);
        } else {
            let (up, round) = moon_at(hour);
            t.sky.sun_dir = dir(up.max(0.05), round);
            let k = smooth(3.0, 15.0, up.to_degrees()) * (1.0 - smooth(-15.0, -9.0, high));
            let m = preset(2);
            (t.sun_color, t.sun_lux, t.space_lux) = (m.sun_color, m.sun_lux * k, m.space_lux * k);
            t.clouds[0] = m.clouds[0] * k;
        }
        t.under(air, night)
    }

    /// The same under these clouds.
    fn under(mut self, air: &Air, night: f32) -> Self {
        let (c, g) = (air.cover, air.gloom);
        if c <= 0.0 && air.fog <= 0.0 && air.white <= 0.0 && air.wet <= 0.0 {
            return self;
        }
        // Hardly any sun gets through, and what does comes from everywhere, without colour.
        let sun = 1.0 - 0.985 * c;
        let dim = 1.0 - 0.52 * g;
        let pale = |v: Vec3, k: f32| v.lerp(Vec3::new(0.94, 0.99, 1.07) * grey(v), k);
        (self.sun_lux, self.space_lux) = (self.sun_lux * sun, self.space_lux * sun);
        self.env *= dim * (1.0 + 0.12 * c);
        for v in [&mut self.sky.zenith, &mut self.sky.horizon, &mut self.sky.below, &mut self.mirror.0, &mut self.mirror.1] {
            *v = pale(*v, c * 0.92) * dim;
        }
        // Overhead it is as bright as at the horizon now, or brighter.
        self.sky.zenith = self.sky.zenith.lerp(self.sky.horizon * 0.82, c * 0.75);
        self.mirror.0 = self.mirror.0.lerp(self.mirror.1 * 0.80, c * 0.75);
        self.mirror.2 *= 1.0 - c;
        self.sky.halo.x *= 1.0 - c;
        for v in [&mut self.fog, &mut self.rim.0, &mut self.sea.0, &mut self.sea.1, &mut self.mist.0] {
            *v = pale(*v, c * 0.85) * dim;
        }
        // Before a white wall of snow or fog the distance is bright.
        self.fog *= 1.0 + 0.18 * air.white;
        self.fog_sun.w *= 1.0 - c;
        self.haze *= lerp(1.0, 0.165, air.fog.powf(0.8));
        self.mist.1 *= 1.0 + 1.6 * air.fog;
        self.rim.1 = lerp(self.rim.1, 0.97, air.fog);
        // Clouds: no gaps any more, lit from above through all of it, dark from below.
        self.cover = lerp(self.cover, 1.42, c);
        self.shade *= 1.0 - c;
        self.clouds[0] = pale(self.clouds[0], c) * (1.0 - 0.80 * c);
        self.clouds[1] = pale(self.clouds[1], c) * (1.0 - 0.55 * g);
        self.clouds[2] = pale(self.clouds[2], c) * (1.0 - 0.45 * g);
        self.clouds[3] = pale(self.clouds[3], c) * dim;
        // By night the clouds hold the light of the city below them.
        let town = c * night;
        self.clouds[2] += Vec3::new(0.200, 0.148, 0.118) * town;
        self.clouds[1] += Vec3::new(0.036, 0.034, 0.036) * town;
        self.clouds[3] += Vec3::new(0.085, 0.066, 0.058) * town;
        for v in [&mut self.sky.zenith, &mut self.sky.horizon, &mut self.fog, &mut self.rim.0] {
            *v += Vec3::new(0.052, 0.043, 0.040) * town;
        }
        let dark = 0.75 * g + 0.15 * c;
        self.windows = self.windows.max(1.15 * dark);
        self.mirror.4 = self.mirror.4.max(0.26 * dark);
        self.neon += 2.0 * g;
        self.indoors *= dim;
        self.grade = (self.grade.0 - 0.006 * c, lerp(self.grade.1, 1.26, c * 0.85), lerp(self.grade.2, 1.62, c), lerp(self.grade.3, -0.42, c));
        // Wet air makes every lamp a halo.
        self.bloom += 0.05 * air.rain + 0.04 * air.fog;
        self
    }
}

/// The three looks made by hand: day, golden hour, night.
fn preset(i: usize) -> TimeOfDay {
    let rgb = |r: f32, g: f32, b: f32| Color::srgb(r, g, b).to_linear().to_vec3();
    let dir = |yaw: f32, pitch: f32| {
        let (y, p) = (yaw.to_radians(), pitch.to_radians());
        Vec3::new(y.sin() * p.cos(), p.sin(), y.cos() * p.cos())
    };
    match i {
        0 => TimeOfDay {
            sky: SkyLook {
                zenith: Vec3::new(0.045, 0.19, 0.56),
                horizon: Vec3::new(0.50, 0.70, 0.88),
                below: Vec3::new(0.42, 0.52, 0.62),
                sun_dir: dir(148.0, 47.0),
                sun: Vec3::new(1.0, 0.94, 0.82),
                halo: Vec2::new(0.55, 90.0),
                cloud: Vec3::new(1.0, 1.0, 1.02),
                cover: 0.47,
                stars: 0.0,
                city_glow: Vec3::ZERO,
            },
            sky_brightness: 3000.0,
            backdrop: 1500.0,
            env: 1650.0,
            sun_color: rgb(1.0, 0.955, 0.87),
            sun_lux: 8_600.0,
            space_lux: 9_600.0,
            fog: rgb(0.58, 0.75, 0.93),
            fog_sun: rgb(1.0, 0.95, 0.85).extend(0.35),
            haze: 4200.0,
            mist: (rgb(0.80, 0.90, 1.0), 0.0050, 2.2),
            sea: (Vec3::new(0.030, 0.095, 0.150), Vec3::new(0.52, 0.66, 0.74)),
            mirror: (Vec3::new(0.09, 0.27, 0.70), Vec3::new(0.62, 0.78, 0.92), 1.0, Vec3::new(0.40, 0.43, 0.47), 0.02),
            rim: (Vec3::new(0.62, 0.76, 0.90), 0.80),
            grade: (-0.002, 1.40, 1.80, -1.38),
            windows: 0.0,
            indoors: 0.42,
            neon: 2.4,
            cue: 0.0,
            bloom: 0.09,
            clouds: [Vec3::new(1.0, 0.95, 0.87) * 1.05, Vec3::new(0.27, 0.35, 0.49), Vec3::new(0.20, 0.23, 0.29), Vec3::new(0.40, 0.52, 0.66)],
            shade: 0.62,
            cover: 0.56,
            lamps: 0.0,
            beams: 0.0,
            open: 1.25,
            eyes: Vec3::new(-2.75, 0.86, 4.6),
            beacon: 6.0,
        },
        1 => TimeOfDay {
            sky: SkyLook {
                zenith: Vec3::new(0.07, 0.13, 0.42),
                horizon: Vec3::new(1.15, 0.42, 0.13),
                below: Vec3::new(0.40, 0.22, 0.22),
                sun_dir: dir(208.0, 9.5),
                sun: Vec3::new(1.0, 0.56, 0.24),
                halo: Vec2::new(1.1, 28.0),
                cloud: Vec3::new(0.95, 0.45, 0.36),
                cover: 0.54,
                stars: 0.0,
                city_glow: Vec3::new(0.10, 0.04, 0.02),
            },
            sky_brightness: 1500.0,
            backdrop: 900.0,
            env: 1050.0,
            sun_color: rgb(1.0, 0.62, 0.33),
            sun_lux: 7_800.0,
            space_lux: 21_000.0,
            fog: rgb(0.56, 0.38, 0.47),
            fog_sun: rgb(1.0, 0.70, 0.42).extend(0.22),
            haze: 3700.0,
            mist: (rgb(1.0, 0.76, 0.66), 0.0050, 0.9),
            sea: (Vec3::new(0.120, 0.080, 0.095), Vec3::new(0.84, 0.62, 0.42)),
            mirror: (Vec3::new(0.13, 0.14, 0.38), Vec3::new(1.05, 0.50, 0.22), 1.6, Vec3::new(0.21, 0.12, 0.13), 0.22),
            rim: (Vec3::new(0.86, 0.42, 0.26), 0.72),
            grade: (0.002, 1.34, 1.60, -1.05),
            windows: 0.75,
            indoors: 0.16,
            neon: 5.0,
            cue: 0.30,
            bloom: 0.13,
            clouds: [Vec3::new(1.0, 0.46, 0.20) * 2.0, Vec3::new(0.15, 0.13, 0.26), Vec3::new(0.46, 0.18, 0.17), Vec3::new(0.95, 0.46, 0.28)],
            shade: 0.40,
            cover: 0.60,
            lamps: 220.0,
            beams: 0.07,
            open: 2.1,
            eyes: Vec3::new(-3.0, 0.76, 3.4),
            beacon: 11.0,
        },
        _ => TimeOfDay {
            sky: SkyLook {
                zenith: Vec3::new(0.007, 0.016, 0.050),
                horizon: Vec3::new(0.060, 0.085, 0.160),
                below: Vec3::new(0.085, 0.066, 0.062),
                sun_dir: dir(120.0, 38.0),
                sun: Vec3::new(0.62, 0.74, 1.0),
                halo: Vec2::new(0.10, 180.0),
                cloud: Vec3::new(0.060, 0.062, 0.105),
                cover: 0.42,
                stars: 1.0,
                city_glow: Vec3::new(0.34, 0.15, 0.13),
            },
            sky_brightness: 1000.0,
            backdrop: 1000.0,
            env: 3500.0,
            sun_color: rgb(0.60, 0.72, 1.0),
            sun_lux: 2300.0,
            space_lux: 2300.0,
            fog: rgb(0.13, 0.11, 0.27),
            fog_sun: rgb(0.5, 0.6, 1.0).extend(0.08),
            haze: 2000.0,
            mist: (rgb(0.62, 0.62, 0.86), 0.0062, 4.2),
            sea: (Vec3::new(0.007, 0.012, 0.030), Vec3::new(0.085, 0.065, 0.165)),
            mirror: (Vec3::new(0.012, 0.016, 0.060), Vec3::new(0.120, 0.070, 0.190), 0.25, Vec3::new(0.030, 0.028, 0.052), 0.34),
            rim: (Vec3::new(0.105, 0.060, 0.170), 0.85),
            grade: (-0.004, 1.28, 1.50, -0.85),
            windows: 1.9,
            indoors: 0.015,
            neon: 7.0,
            cue: 0.85,
            bloom: 0.17,
            clouds: [Vec3::new(0.52, 0.64, 1.0) * 0.26, Vec3::new(0.030, 0.040, 0.105), Vec3::new(0.125, 0.075, 0.130), Vec3::new(0.090, 0.085, 0.170)],
            shade: 0.45,
            cover: 0.57,
            lamps: 1200.0,
            beams: 0.24,
            open: 1.5,
            eyes: Vec3::new(-4.8, 0.50, 1.6),
            beacon: 18.0,
        },
    }
}

/// Texels across the pictures of the sky: seen, as light with the city in it, and as light
/// for rays, which find the city by themselves. While the hour runs they are painted
/// smaller, and more often.
const SIZES: [usize; 3] = [128, 512, 128];

/// The sky as it is just now, and the pictures of it.
#[derive(Resource)]
pub struct Skies {
    t: TimeOfDay,
    seen: Handle<Image>,
    light: Handle<Image>,
    open: Handle<Image>,
    around: Option<Arc<Panorama>>,
    painting: Option<(Key, Task<Vec<Image>>)>,
    /// What the pictures show, and whether light has to be filtered from them again.
    painted: Option<Key>,
    filter: bool,
    /// How dark it is, 0 to 1, and how bright a flash of lightning just now.
    night: f32,
    pub glare: f32,
    pub jumps: u32,
}

/// What a picture of the sky depends on, coarse enough that small changes do not count.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Key {
    hour: f32,
    air: Air,
}

impl Key {
    /// How far two of them are apart: 1 is worth painting anew.
    fn off(&self, o: &Self) -> f32 {
        let (a, b) = (sun_at(self.hour).0, sun_at(o.hour).0);
        // Around sunset a degree changes everything, at noon and by night nothing does.
        let low = 1.0 - smooth(0.10, 0.45, a.abs().min(b.abs()));
        let hours = ((self.hour - o.hour + 12.0).rem_euclid(24.0) - 12.0).abs();
        let (x, y) = (&self.air, &o.air);
        let air = (x.cover - y.cover).abs() + (x.gloom - y.gloom).abs() + (x.fog - y.fog).abs() * 0.5 + (x.white - y.white).abs() * 0.5;
        hours * (1.6 + 6.0 * low) + air * 7.0
    }
}

impl Default for Skies {
    fn default() -> Self {
        let none = Handle::default;
        Self { t: TimeOfDay::at(13.0, &Air::default()), seen: none(), light: none(), open: none(), around: None, painting: None, painted: None, filter: false, night: 0.0, glare: 0.0, jumps: 0 }
    }
}

impl Skies {
    /// Skies without a picture, for tests that only count things.
    #[cfg(test)]
    pub fn blank() -> Self {
        Self::default()
    }

    /// The light clouds stand in.
    pub fn air(&self) -> Light {
        let t = &self.t;
        let [sun, above, below, haze] = t.clouds;
        Light { sun_dir: t.sky.sun_dir, sun, above, below, haze, cover: t.cover, gain: t.sky_brightness * (1.0 + 5.0 * self.glare), shadow: t.shade }
    }

    /// Way to the moon, and how bright it is.
    pub fn moon(&self, hour: f32) -> Vec4 {
        let (up, round) = moon_at(hour);
        let d = Vec3::new(round.sin() * up.cos(), up.sin(), round.cos() * up.cos());
        d.extend(1.15 * self.night * smooth(0.02, 0.10, up))
    }

    /// How bright the disc of the sun is, for a sky that is only painted.
    pub fn disc(&self) -> f32 {
        9.0 * (1.0 - self.night) * smooth(-0.01, 0.03, self.t.sky.sun_dir.y)
    }

    /// How many stars can be seen, and how far they have turned.
    pub fn stars(&self, hour: f32) -> Vec2 {
        Vec2::new(0.55 * self.night * self.night, -hour * std::f32::consts::TAU / 24.0)
    }

    /// Share of its full strength a lamp of ours may have without glaring: less after dark.
    pub fn daylight(&self) -> f32 {
        1.0 - 0.72 * self.night
    }

    /// How brightly neon burns.
    pub fn neon(&self) -> f32 {
        self.t.neon
    }

    /// How brightly street lamps burn, for light that comes from them.
    pub fn lamps(&self) -> f32 {
        self.t.lamps
    }

    /// Light that a car's lamps throw on the road, and how bright beacons are.
    pub fn beams(&self) -> f32 {
        self.t.beams
    }
    pub fn beacon(&self) -> f32 {
        self.t.beacon
    }

    /// For eyes that get used to the dark: usual brightness in stops, the share of what is
    /// missing below it that is made up for, and at most.
    pub fn eyes(&self) -> Vec3 {
        self.t.eyes
    }

    /// Light on whatever falls from the sky, as the camera sees it.
    pub fn falling(&self) -> Vec3 {
        let t = &self.t;
        let gain = Exposure::default().exposure();
        // The sky's own, and by night what the city sends up.
        t.sky.horizon.lerp(t.sky.zenith, 0.4) * t.env * gain * (1.15 + 9.0 * self.glare) + Vec3::new(1.0, 0.80, 0.58) * 0.055 * (t.lamps / 1200.0)
    }

    /// What rays need to know: the numbers, the sky as seen, and the sky as a light.
    pub fn for_rays(&self) -> Option<(RaysUniform, Handle<Image>, Handle<Image>)> {
        let t = &self.t;
        let gain = Exposure::default().exposure();
        let sun = t.sun_color * t.sun_lux * gain;
        let around = t.sky.horizon.lerp(t.sky.zenith, 0.45) * t.env * gain;
        // Streets see half the sky, and walls the sun has warmed.
        let ambient = around * 0.42 + sun * t.sky.sun_dir.y.max(0.1) * 0.05 + Vec3::new(1.0, 0.74, 0.46) * t.windows * 0.035;
        let flash = 1.0 + 9.0 * self.glare;
        let u = RaysUniform {
            // A little wider than the real one, for softer edges.
            sun: t.sky.sun_dir.extend(0.999_975),
            sun_light: sun.extend(gain),
            sky: Vec4::new(t.sky_brightness * flash, t.env * t.open * flash, 1.7308 / (t.haze * 1.35), 0.0),
            ambient: (ambient * flash).extend(1.0),
            haze: (t.fog * (1.0 + 2.5 * self.glare)).extend(0.0),
            ..default()
        };
        Some((u, self.seen.clone(), self.open.clone()))
    }
}

/// Paint the pictures of the sky for a look.
fn paint(t: &TimeOfDay, around: Option<&Panorama>, sizes: [usize; 3]) -> Vec<Image> {
    let day = Daylight { sun: t.sun_color * t.sun_lux / (std::f32::consts::PI * t.env.max(1.0)), lamps: t.windows * 1000.0 / t.env.max(1.0) * 0.55, lit: t.mirror.4 };
    // Sun, moon and stars are drawn sharp elsewhere.
    let bare = SkyLook { stars: 0.0, ..t.sky };
    vec![
        sky_cubemap(&bare, sizes[0], Use::Painted, None),
        sky_cubemap(&t.sky, sizes[1], Use::Light, around.map(|a| (a, day))),
        sky_cubemap(&t.sky, sizes[2], Use::Light, None),
    ]
}

#[derive(Component)]
pub struct Sun;

/// Haze pooled in the streets around the camera.
#[derive(Component)]
pub struct Mist;

/// How wide it is. Past the range of the shadow maps mist takes light and gives
/// none back, which would paint the horizon black.
const MIST: f32 = 800.0;

pub fn drift(cam: Query<&Transform, (With<MainCamera>, Without<Mist>)>, mut mist: Query<&mut Transform, With<Mist>>) {
    let Ok(cam) = cam.single() else { return };
    for mut t in &mut mist {
        (t.translation.x, t.translation.z) = (cam.translation.x, cam.translation.z);
    }
}

#[derive(Component)]
pub struct Planet;

#[derive(Component)]
pub struct Sea;

/// Water around the city: deep near the shore, then ever more like the sky it
/// meets. Unlit, because a mirror this large and this grazing only shimmers.
fn sea(near: Vec3, far: Vec3) -> Mesh {
    const SIDES: u32 = 72;
    // Radius, and how much of the horizon's colour has taken over.
    const RINGS: [(f32, f32); 8] =
        [(820.0, 0.0), (1300.0, 0.10), (2000.0, 0.30), (3200.0, 0.55), (5500.0, 0.78), (9000.0, 0.92), (15_000.0, 0.98), (30_000.0, 1.0)];
    let (mut pos, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for (k, (r, t)) in RINGS.into_iter().enumerate() {
        for i in 0..SIDES {
            let a = i as f32 / SIDES as f32 * std::f32::consts::TAU;
            pos.push([a.cos() * r, 0.0, a.sin() * r]);
            let c = near.lerp(far, t);
            col.push([c.x, c.y, c.z, 1.0]);
            if k + 1 < RINGS.len() {
                let (a0, a1) = (k as u32 * SIDES + i, k as u32 * SIDES + (i + 1) % SIDES);
                idx.extend([a0, a1 + SIDES, a0 + SIDES, a0, a1, a1 + SIDES]);
            }
        }
    }
    let up = vec![[0.0, 1.0, 0.0]; pos.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, up)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// Haze standing round the edge of the world.
#[derive(Component)]
pub struct Rim;

/// A wide band, thickest just above the horizon and gone a little further up.
fn rim(c: Vec3, thick: f32) -> Mesh {
    const N: u32 = 64;
    const R: f32 = 3300.0;
    let rows = [(-420.0, 0.75), (-20.0, 1.0), (60.0, 0.92), (180.0, 0.55), (360.0, 0.20), (620.0, 0.0)];
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for (y, a) in rows {
        for k in 0..=N {
            let (s, co) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
            pos.push([s * R, y, co * R]);
            col.push([c.x, c.y, c.z, a * thick]);
        }
    }
    for r in 0..rows.len() as u32 - 1 {
        for k in 0..N {
            let a = r * (N + 1) + k;
            let up = a + N + 1;
            idx.extend([a, a + 1, up, a + 1, up + 1, up]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

#[allow(clippy::too_many_arguments)]
pub fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    room: Res<Room>,
    city: Res<CityRes>,
) {
    let around = Arc::new(Panorama::new(&city.city));
    let t = TimeOfDay::at(room.hour, &room.air);
    let mut cubes = paint(&t, Some(&around), SIZES);
    let (open, light, seen) = (cubes.pop(), cubes.pop(), cubes.pop());
    let mut keep = |i: Option<Image>| i.map_or_else(default, |i| images.add(i));
    commands.insert_resource(Skies {
        t,
        seen: keep(seen),
        light: keep(light),
        open: keep(open),
        around: Some(around),
        painted: Some(Key { hour: room.hour, air: room.air }),
        filter: true,
        ..default()
    });
    commands.spawn((
        Sun,
        DirectionalLight { shadow_maps_enabled: true, shadow_depth_bias: 0.04, shadow_normal_bias: 2.4, ..default() },
        SunDisk { angular_size: 0.012, intensity: 1.0 },
        Transform::default(),
    ));
    // What a stroke of lightning throws on the city, for the few pictures it lasts.
    commands.spawn((Flash, DirectionalLight { illuminance: 0.0, color: Color::srgb(0.78, 0.86, 1.0), shadow_maps_enabled: false, ..default() }, Transform::default(), Visibility::Hidden));
    commands.spawn((Planet, Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256)))));
    // The city is an island. Water carries the view on to the horizon.
    commands.spawn((
        Sea,
        Mesh3d(meshes.add(sea(Vec3::ZERO, Vec3::ZERO))),
        MeshMaterial3d(mats.add(StandardMaterial { unlit: true, fog_enabled: false, ..default() })),
        Transform::from_xyz(0.0, -1.5, 0.0),
        NotShadowCaster,
        NoFrustumCulling,
    ));
    commands.spawn((
        Rim,
        Mesh3d(meshes.add(rim(Vec3::ZERO, 0.0))),
        MeshMaterial3d(mats.add(StandardMaterial { unlit: true, fog_enabled: false, alpha_mode: AlphaMode::Blend, cull_mode: None, ..default() })),
        Transform::default(),
        NotShadowCaster,
        NoFrustumCulling,
    ));
    // Thick at street level, gone by the rooftops, and thinning out sideways.
    const LAYERS: u32 = 64;
    const ACROSS: u32 = 24;
    let mut data = Vec::new();
    for z in 0..ACROSS {
        for y in 0..LAYERS {
            let h = 1.0 - (y as f32 + 0.5) / LAYERS as f32;
            let edge = (h * 8.0).min(1.0) * ((1.0 - h) * 40.0).min(1.0);
            for x in 0..ACROSS {
                let side = |k: u32| (k as f32 + 0.5) / ACROSS as f32 * 2.0 - 1.0;
                let out = Vec2::new(side(x), side(z)).length();
                let fade = 1.0 - ((out - 0.55) / 0.40).clamp(0.0, 1.0);
                data.push(((-h * 3.6).exp() * edge * fade * 255.0) as u8);
            }
        }
    }
    let size = Extent3d { width: ACROSS, height: LAYERS, depth_or_array_layers: ACROSS };
    let density = Image::new(size, TextureDimension::D3, data, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    commands.spawn((
        Mist,
        FogVolume { density_texture: Some(images.add(density)), ..default() },
        Transform::from_xyz(0.0, 70.0, 0.0).with_scale(Vec3::new(MIST, 140.0, MIST)),
        Visibility::Hidden,
    ));
}

/// Light of a stroke of lightning.
#[derive(Component)]
pub struct Flash;

/// Which way the last stroke was, for its light.
#[derive(Resource, Default)]
pub struct Struck(pub Vec3);

/// The look of this moment, and whatever goes by it from picture to picture: light, haze
/// and the sky itself.
pub fn follow(
    mut skies: ResMut<Skies>,
    (room, quality, struck): (Res<Room>, Res<Quality>, Res<Struck>),
    mut sun: Query<(&mut DirectionalLight, &mut Transform), (With<Sun>, Without<Flash>)>,
    mut flash: Query<(&mut DirectionalLight, &mut Transform, &mut Visibility), (With<Flash>, Without<Sun>)>,
    mut camera: Query<(Option<&mut DistanceFog>, Option<&mut Skybox>, Option<&mut EnvironmentMapLight>, Option<&mut GeneratedEnvironmentMapLight>, Option<&mut VolumetricFog>), With<MainCamera>>,
) {
    let t = TimeOfDay::at(room.hour, &room.air);
    let high = sun_at(room.hour).0.to_degrees();
    let night = 1.0 - smooth(-9.0, 0.5, high);
    let glare = skies.glare;
    (skies.t, skies.night, skies.jumps) = (t, night, room.jumps);
    let real = quality.atmosphere;
    if let Ok((mut l, mut tf)) = sun.single_mut() {
        // The atmosphere tints sunlight by itself; the moon is ours either way.
        let c = t.sun_color.lerp(Vec3::ONE, if real { 1.0 - night } else { 0.0 });
        l.color = Color::linear_rgb(c.x, c.y, c.z);
        l.illuminance = if real { t.space_lux } else { t.sun_lux };
        let to = Transform::IDENTITY.looking_to(-t.sky.sun_dir, Vec3::Y).rotation;
        // Small steps would only make the edges of shadows crawl.
        if tf.rotation.angle_between(to) > 0.0004 {
            tf.rotation = to;
        }
    }
    if let Ok((mut l, mut tf, mut v)) = flash.single_mut() {
        v.set_if_neq(if glare > 0.01 { Visibility::Inherited } else { Visibility::Hidden });
        if glare > 0.01 {
            l.illuminance = 18_000.0 * glare;
            tf.rotation = Transform::IDENTITY.looking_to(-struck.0.normalize_or(Vec3::Y), Vec3::X).rotation;
        }
    }
    let f = t.fog * (1.0 + 2.5 * glare);
    for (fog, sky, env, made, shafts) in &mut camera {
        if let Some(mut fog) = fog {
            // The atmosphere brings its own blue distance; keep a touch of haze so the far
            // skyline still falls away.
            fog.color = Color::linear_rgb(f.x, f.y, f.z);
            let d = t.fog_sun;
            fog.directional_light_color = Color::linear_rgba(d.x, d.y, d.z, d.w);
            fog.falloff = FogFalloff::from_visibility_squared(if real { t.haze * 1.35 } else { t.haze });
        }
        if let Some(mut sky) = sky {
            // Without an atmosphere this is the sky. With one it is what that knows nothing of:
            // the last light of dusk, and the faint light of the night.
            let dusk = if real { 1.0 - smooth(-2.6, 2.2, high) } else { 1.0 };
            sky.brightness = (t.sky_brightness * dusk * (1.0 + 4.0 * glare)).max(0.001);
        }
        let light = t.env * (1.0 + 5.0 * glare);
        if let Some(mut e) = env {
            e.intensity = light;
        }
        if let Some(mut e) = made {
            e.intensity = light;
        }
        if let Some(mut s) = shafts {
            s.ambient_intensity = lerp(0.035, 0.010, night);
            let c = t.mist.0;
            s.ambient_color = Color::linear_rgb(c.x, c.y, c.z);
        }
    }
}

/// What is set less often than for every picture: materials, glow and tone. And all of it
/// for whoever is new.
pub fn apply(
    mut commands: Commands,
    skies: Res<Skies>,
    (quality, room, stamp, time): (Res<Quality>, Res<Room>, ResMut<Stamp>, Res<Time<Real>>),
    fresh: Query<(), Or<(Added<MainCamera>, Added<Lens>)>>,
    (camera, lens): (Query<Entity, With<MainCamera>>, Query<Entity, With<Lens>>),
    mut mist: Query<(&mut FogVolume, &mut Visibility), With<Mist>>,
    (settings, args, able): (Res<Settings>, Res<Args>, Res<Able>),
    mats: Res<CityMaterials>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    (mut facades, mut outdoor): (ResMut<Assets<FacadeMaterial>>, ResMut<Assets<OutdoorMaterial>>),
    mut meshes: ResMut<Assets<Mesh>>,
    water: Query<&Mesh3d, (With<Sea>, Without<Rim>)>,
    edge: Query<&Mesh3d, With<Rim>>,
    (mut last, mut wait): (Local<Option<(Key, Lighting, bool)>>, Local<f32>),
) {
    let mode = lighting(&settings, &args, *able);
    let now = Key { hour: room.hour, air: room.air };
    *wait -= time.delta_secs();
    let new = !fresh.is_empty() || quality.is_changed() || mats.is_changed();
    // Changes come in small steps, five times a second at the most.
    let (moved, other) = last.map_or((1.0, true), |l| (now.off(&l.0) + (now.air.wet - l.0.air.wet).abs() * 9.0 + (now.air.white - l.0.air.white).abs() * 9.0, l.1 != mode || l.2 != quality.atmosphere));
    if !(new || other || (moved > 0.03 && *wait <= 0.0)) {
        return;
    }
    *last = Some((now, mode, quality.atmosphere));
    *wait = 0.2;
    stamp.into_inner().0 += 1;
    let t = &skies.t;
    let color = |v: Vec3| Color::linear_rgb(v.x, v.y, v.z);
    for (mut m, mut v) in &mut mist {
        v.set_if_neq(if quality.shafts.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        m.fog_color = color(t.mist.0);
        m.density_factor = t.mist.1;
        m.scattering = 0.55;
        // Mist, not smoke: it glows with the light it catches.
        m.absorption = 0.0;
        m.scattering_asymmetry = 0.35;
        m.light_intensity = t.mist.2;
    }
    for m in &water {
        let _ = meshes.insert(&m.0, sea(t.sea.0, t.sea.1));
    }
    for m in &edge {
        let _ = meshes.insert(&m.0, rim(t.rim.0, t.rim.1));
    }
    if new || other {
        for e in &camera {
            let mut c = commands.entity(e);
            if let Some(steps) = quality.shafts {
                c.insert(VolumetricFog { step_count: steps, ambient_color: color(t.mist.0), ambient_intensity: 0.035, jitter: 0.6 });
            }
            c.insert((
                Skybox { image: Some(skies.seen.clone()), brightness: 0.001, ..default() },
                GeneratedEnvironmentMapLight { environment_map: skies.light.clone(), intensity: t.env, ..default() },
                DistanceFog { color: color(t.fog), directional_light_exponent: 24.0, falloff: FogFalloff::from_visibility_squared(t.haze), ..default() },
            ));
        }
    }
    for e in &lens {
        commands.entity(e).insert((
            Bloom { intensity: t.bloom, ..Bloom::NATURAL },
            ColorGrading {
                global: ColorGradingGlobal { exposure: t.grade.3, temperature: t.grade.0, post_saturation: t.grade.1, ..default() },
                // The same for all three: where shadows end Bevy 0.20 mixes in the
                // highlights by mistake, and any difference draws a hard edge there.
                shadows: bite(t.grade.2),
                midtones: bite(t.grade.2),
                highlights: bite(t.grade.2),
            },
        ));
    }
    for (look, handle) in &mats.plain {
        let glow = if let Some(c) = neon_color(*look) {
            c * t.neon
        } else if let Some(c) = cue_color(*look) {
            c * t.cue
        } else if matches!(*look, Look::Sign | Look::Plate) {
            // Back-lit after dark, plain print by day.
            LinearRgba::WHITE * (t.windows * 1.1)
        } else if *look == Look::Skylight {
            // Shops and halls have their lights on at any hour.
            LinearRgba::WHITE * (t.windows * 1.3).max(0.60)
        } else if *look == Look::Pool {
            if let Some(mut m) = assets.get_mut(handle) {
                // Path traced light comes from the lamps themselves.
                let k = if mode == Lighting::PathTraced { 0.0 } else { 0.70 * t.lamps / 1200.0 };
                m.base_color = Color::LinearRgba(LinearRgba::rgb(0.58, 0.36, 0.18) * k);
            }
            continue;
        } else {
            continue;
        };
        if let Some(mut m) = assets.get_mut(handle) {
            m.emissive = LinearRgba { alpha: 1.0, ..glow };
        }
    }
    let mip = (quality.texture as f32 / 8.0).log2();
    let (top, low, glint, city, lit) = t.mirror;
    let sun = t.sky.sun;
    let ground = Vec4::new(room.air.wet, room.air.white, room.air.rain, room.air.wind);
    for (look, handle) in &mats.outdoor {
        let Some(mut m) = outdoor.get_mut(handle) else { continue };
        m.extension.ground = ground;
        m.extension.room = if mode == Lighting::Standard { Vec4::new(1.0, 1.0, 0.0, 0.0) } else { Vec4::new(0.0, 0.0, 1.0, 0.0) };
        if let Some(c) = cue_color(*look) {
            m.base.emissive = LinearRgba { alpha: 1.0, ..c * t.cue };
        }
    }
    for (look, handle) in &mats.facades {
        let Some(mut m) = facades.get_mut(handle) else { continue };
        let floor = look.floor();
        m.base.emissive = match look {
            _ if floor.is_some() => LinearRgba::BLACK,
            // Shops have their lights on at any hour. This is what rays see of them.
            Look::Shop => LinearRgba::rgb(0.50, 0.38, 0.25) * (t.windows * 1.3).max(0.60),
            Look::Clad | Look::Vista => LinearRgba::BLACK,
            _ => LinearRgba::WHITE * t.windows,
        };
        m.extension.scene = Scene {
            power: Vec4::new(t.windows * 1.5 + 0.10, t.indoors, mip, if *look == Look::Frame { -1.0 } else if *look == Look::Shop { -3.0 } else if *look == Look::Vista { -4.0 } else if *look == Look::Clad { -5.0 } else { floor.unwrap_or(0.0) }),
            sky_top: top.extend(0.0),
            sky_low: low.extend(0.0),
            sun: t.sky.sun_dir.extend(glint),
            sun_color: sun.extend(0.0),
            city: city.extend(lit),
            ground,
        };
    }
}

/// Counts how often the materials were set anew, for whoever has copies of them.
#[derive(Resource, Default)]
pub struct Stamp(pub u32);

/// Paint the sky again in the background once it has changed enough, and have the light in
/// it filtered. Bevy would do that for every picture; it goes on for a few and is stopped.
pub fn repaint(
    mut commands: Commands,
    mut skies: ResMut<Skies>,
    room: Res<Room>,
    city: Res<CityRes>,
    mut images: ResMut<Assets<Image>>,
    camera: Query<(Entity, Has<GeneratedEnvironmentMapLight>, Has<EnvironmentMapLight>), With<MainCamera>>,
    time: Res<Time<Real>>,
    (mut age, mut since): (Local<f32>, Local<f32>),
) {
    if city.is_changed() && !city.is_added() {
        skies.around = Some(Arc::new(Panorama::new(&city.city)));
        skies.painted = None;
    }
    let now = Key { hour: room.hour, air: room.air };
    *since += time.delta_secs();
    let s = &mut *skies;
    if let Some((key, task)) = &mut s.painting
        && let Some(done) = block_on(poll_once(task))
    {
        for (h, i) in [&s.seen, &s.light, &s.open].into_iter().zip(done) {
            let _ = images.insert(h, i);
        }
        (s.painted, s.filter) = (Some(*key), true);
        s.painting = None;
    }
    if s.painting.is_none() && s.around.is_some() {
        let off = s.painted.map_or(9.0, |p| now.off(&p));
        // Large pictures once things stand still, small ones on the way there.
        let moving = room.climate.now.cycle.is_some() || room.clock - room.climate.since < 12.0;
        if off > if moving { 0.22 } else { 0.02 } && (*since > 1.2 || off > 3.0) {
            let (t, around) = (s.t, s.around.clone());
            let sizes = if moving { [64, 256, 64] } else { SIZES };
            *since = 0.0;
            s.painting = Some((now, AsyncComputeTaskPool::get().spawn(async move { paint(&t, around.as_deref(), sizes) })));
        }
    }
    let Ok((e, filtering, has)) = camera.single() else { return };
    if s.filter {
        s.filter = false;
        *age = 0.0;
        if !filtering {
            commands.entity(e).insert(GeneratedEnvironmentMapLight { environment_map: s.light.clone(), intensity: s.t.env, ..default() });
        }
    } else if filtering && has {
        // Shaders may still be building at first.
        *age += time.delta_secs().min(0.05);
        if *age > if time.elapsed_secs() < 20.0 { 5.0 } else { 0.25 } {
            commands.entity(e).remove::<GeneratedEnvironmentMapLight>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_has_no_steps_in_it() {
        let clear = Air { wind: 0.25, ..default() };
        let mut last = TimeOfDay::at(0.0, &clear);
        for k in 1..=4800 {
            let hour = k as f32 * 0.005;
            let t = TimeOfDay::at(hour, &clear);
            let step = |a: f32, b: f32, most: f32, what: &str| assert!((a - b).abs() < most, "{what} steps from {a} to {b} at {hour}");
            step(last.env, t.env, 40.0, "light");
            step(last.space_lux, t.space_lux, 640.0, "sun");
            step(last.windows, t.windows, 0.03, "windows");
            step(last.haze, t.haze, 60.0, "haze");
            step(grey(last.fog), grey(t.fog), 0.01, "fog");
            // Sun and moon take turns while neither gives light.
            if last.sky.sun_dir.distance(t.sky.sun_dir) > 0.05 {
                assert!(t.space_lux.max(last.space_lux) < 120.0, "the light jumps at {hour}: {}", t.space_lux);
            }
            last = t;
        }
    }

    #[test]
    fn the_hours_made_by_hand_are_still_what_they_were() {
        let clear = Air { wind: 0.25, ..default() };
        for (hour, k) in [(13.0, 0), (0.0, 2)] {
            let (t, p) = (TimeOfDay::at(hour, &clear), preset(k));
            assert!((t.env - p.env).abs() < 1.0 && (t.haze - p.haze).abs() < 1.0 && t.sky.horizon.distance(p.sky.horizon) < 0.001, "{hour}");
        }
        let t = TimeOfDay::at(18.95, &clear);
        assert!(t.sky.horizon.distance(preset(1).sky.horizon) < 0.15, "{:?}", t.sky.horizon);
        // Lamps are out by day and on at night, on at dusk before the last light goes.
        assert!(TimeOfDay::at(13.0, &clear).lamps < 1.0 && TimeOfDay::at(19.4, &clear).lamps > 500.0 && TimeOfDay::at(7.5, &clear).lamps < 1.0);
    }

    #[test]
    fn weather_shows_in_the_light() {
        let look = |air: Air| TimeOfDay::at(13.0, &air);
        let (clear, fog) = (look(default()), look(Air { cover: 0.95, gloom: 0.35, fog: 0.85, ..default() }));
        let storm = look(Air { cover: 1.0, gloom: 1.0, fog: 0.45, rain: 1.0, wet: 1.0, storm: 1.0, ..default() });
        assert!(fog.space_lux < clear.space_lux * 0.15 && fog.haze < clear.haze * 0.4 && fog.shade < 0.05);
        assert!(storm.env < fog.env * 0.8 && storm.windows > 0.6 && storm.lamps > 300.0, "{} {}", storm.windows, storm.lamps);
        // Grey: hardly any colour left in the sky.
        let tint = |v: Vec3| (v.max_element() - v.min_element()) / v.max_element();
        assert!(tint(fog.sky.horizon) < tint(clear.sky.zenith) * 0.35);
    }
}
