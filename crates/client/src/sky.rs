//! Sun, sky, fog and the three times of day.

use crate::args::Args;
use crate::binds::Action;
use crate::settings::{Lighting, Settings};
use crate::clouds::Air;
use crate::city_view::{CityMaterials, CityRes, FacadeMaterial, Look, Scene, cue_color, neon_color};
use crate::player::MainCamera;
use crate::skybox::{Daylight, Panorama, SkyLook, Use, sky_cubemap};
use crate::graphics::Quality;
use crate::upscale::Lens;
use crate::rays::{Able, RaysUniform, lighting};
use bevy::asset::RenderAssetUsages;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{Atmosphere, EnvironmentMapLight, FogVolume, GeneratedEnvironmentMapLight, NotShadowCaster, Skybox, SunDisk, VolumetricFog};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::post_process::bloom::Bloom;
use bevy::camera::Exposure;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};

pub const NAMES: [&str; 3] = ["Day", "Sunset", "Neon Night"];

struct TimeOfDay {
    sky: SkyLook,
    /// Brightness of the painted sky, and of the clouds behind the atmosphere.
    sky_brightness: f32,
    backdrop: f32,
    env: f32,
    sun_color: Color,
    /// Sunlight on the ground without an atmosphere, and above it with one.
    sun_lux: f32,
    space_lux: f32,
    fog: Color,
    fog_sun: Color,
    /// Distance at which contrast is nearly gone.
    haze: f32,
    /// Street-level mist for light shafts: colour, density, and light gain.
    /// Bevy dims in-scattering by the volume's size, so a city-wide one needs a
    /// very low density and some gain to look like mist instead of smoke.
    mist: (Color, f32, f32),
    /// Water by the shore and at the horizon.
    sea: (LinearRgba, LinearRgba),
    /// The mirror image in glass and puddles: sky overhead, sky low down, the sun's
    /// glint, and the buildings opposite with the share of their lit windows.
    mirror: (Vec3, Vec3, f32, Vec3, f32),
    /// Haze along the horizon: colour and how thick.
    rim: (LinearRgba, f32),
    /// Grading: warmth, saturation, contrast.
    grade: (f32, f32, f32),
    windows: f32,
    /// Daylight reaching the rooms behind the glass.
    indoors: f32,
    neon: f32,
    /// Glow of the painted runner cues.
    cue: f32,
    bloom: f32,
}

fn preset(i: usize) -> TimeOfDay {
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
            sun_color: Color::srgb(1.0, 0.955, 0.87),
            sun_lux: 8_600.0,
            space_lux: 9_600.0,
            fog: Color::srgb(0.58, 0.75, 0.93),
            fog_sun: Color::srgba(1.0, 0.95, 0.85, 0.35),
            haze: 4200.0,
            mist: (Color::srgb(0.80, 0.90, 1.0), 0.0050, 2.2),
            sea: (LinearRgba::rgb(0.030, 0.095, 0.150), LinearRgba::rgb(0.52, 0.66, 0.74)),
            mirror: (Vec3::new(0.09, 0.27, 0.70), Vec3::new(0.62, 0.78, 0.92), 1.0, Vec3::new(0.40, 0.43, 0.47), 0.02),
            rim: (LinearRgba::rgb(0.62, 0.76, 0.90), 0.80),
            grade: (-0.010, 1.20, 1.05),
            windows: 0.0,
            indoors: 0.42,
            neon: 2.4,
            cue: 0.0,
            bloom: 0.09,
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
            sun_color: Color::srgb(1.0, 0.62, 0.33),
            sun_lux: 7_800.0,
            space_lux: 21_000.0,
            fog: Color::srgb(0.56, 0.38, 0.47),
            fog_sun: Color::srgba(1.0, 0.70, 0.42, 0.22),
            haze: 3700.0,
            mist: (Color::srgb(1.0, 0.76, 0.66), 0.0050, 0.9),
            sea: (LinearRgba::rgb(0.120, 0.080, 0.095), LinearRgba::rgb(0.84, 0.62, 0.42)),
            mirror: (Vec3::new(0.13, 0.14, 0.38), Vec3::new(1.05, 0.50, 0.22), 1.6, Vec3::new(0.21, 0.12, 0.13), 0.22),
            rim: (LinearRgba::rgb(0.86, 0.42, 0.26), 0.72),
            grade: (0.012, 1.14, 1.06),
            windows: 0.75,
            indoors: 0.16,
            neon: 5.0,
            cue: 0.30,
            bloom: 0.13,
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
            sun_color: Color::srgb(0.60, 0.72, 1.0),
            sun_lux: 2300.0,
            space_lux: 2300.0,
            fog: Color::srgb(0.13, 0.11, 0.27),
            fog_sun: Color::srgba(0.5, 0.6, 1.0, 0.08),
            haze: 2000.0,
            mist: (Color::srgb(0.62, 0.62, 0.86), 0.0062, 4.2),
            sea: (LinearRgba::rgb(0.007, 0.012, 0.030), LinearRgba::rgb(0.085, 0.065, 0.165)),
            mirror: (Vec3::new(0.012, 0.016, 0.060), Vec3::new(0.120, 0.070, 0.190), 0.25, Vec3::new(0.030, 0.028, 0.052), 0.34),
            rim: (LinearRgba::rgb(0.105, 0.060, 0.170), 0.85),
            grade: (-0.006, 1.22, 1.07),
            windows: 1.9,
            indoors: 0.015,
            neon: 7.0,
            cue: 0.85,
            bloom: 0.17,
        },
    }
}

fn l_rgb(c: Color) -> Vec3 {
    c.to_linear().to_vec3()
}

#[derive(Resource, Default)]
pub struct Skies {
    images: Vec<Handle<Image>>,
    /// Clouds, stars and city glow alone, for behind the atmosphere.
    backdrops: Vec<Handle<Image>>,
    lights: Vec<Handle<Image>>,
    /// The same without the city, for rays that find the city by themselves.
    open: Vec<Handle<Image>>,
    pub current: usize,
}

impl Skies {
    /// Skies without a picture, for tests that only count things.
    #[cfg(test)]
    pub fn blank() -> Self {
        let none = || vec![Handle::default(); 3];
        Self { images: none(), backdrops: none(), lights: none(), open: none(), current: 0 }
    }

    /// The light clouds stand in at this hour.
    pub fn air(&self) -> Air {
        let t = preset(self.current);
        // Sun, open sky, light from the ground, air at the horizon; darkness of shadows
        // and how much is covered.
        let (sun, above, below, haze, shadow, cover) = [
            (Vec3::new(1.0, 0.95, 0.87) * 1.05, Vec3::new(0.27, 0.35, 0.49), Vec3::new(0.20, 0.23, 0.29), Vec3::new(0.40, 0.52, 0.66), 0.62, 0.56),
            (Vec3::new(1.0, 0.46, 0.20) * 2.0, Vec3::new(0.15, 0.13, 0.26), Vec3::new(0.46, 0.18, 0.17), Vec3::new(0.95, 0.46, 0.28), 0.40, 0.60),
            (Vec3::new(0.52, 0.64, 1.0) * 0.26, Vec3::new(0.030, 0.040, 0.105), Vec3::new(0.125, 0.075, 0.130), Vec3::new(0.090, 0.085, 0.170), 0.45, 0.57),
        ][self.current.min(2)];
        Air { sun_dir: t.sky.sun_dir, sun, above, below, haze, cover, gain: t.sky_brightness, shadow }
    }

    /// How brightly neon burns at this hour.
    pub fn neon(&self) -> f32 {
        preset(self.current).neon
    }

    /// How brightly street lamps burn, for light that comes from them.
    pub fn lamps(&self) -> f32 {
        [0.0, 220.0, 1200.0][self.current.min(2)]
    }

    /// What rays need to know about the time of day: the numbers, the sky as seen, and
    /// the sky as a light.
    pub fn for_rays(&self) -> Option<(RaysUniform, Handle<Image>, Handle<Image>)> {
        let t = preset(self.current);
        let gain = Exposure::default().exposure();
        let sun = l_rgb(t.sun_color) * t.sun_lux * gain;
        let around = t.sky.horizon.lerp(t.sky.zenith, 0.45) * t.env * gain;
        // Streets see half the sky, and walls the sun has warmed.
        let ambient = around * 0.42 + sun * t.sky.sun_dir.y.max(0.1) * 0.05 + Vec3::new(1.0, 0.74, 0.46) * t.windows * 0.035;
        let fog = t.fog.to_linear();
        let u = RaysUniform {
            // A little wider than the real one, for softer edges.
            sun: t.sky.sun_dir.extend(0.999_975),
            sun_light: sun.extend(gain),
            sky: Vec4::new(t.sky_brightness, t.env * [1.25, 2.1, 1.5][self.current], 1.7308 / (t.haze * 1.35), 0.0),
            ambient: ambient.extend(1.0),
            haze: Vec4::new(fog.red, fog.green, fog.blue, 0.0),
            ..default()
        };
        Some((u, self.images.get(self.current)?.clone(), self.open.get(self.current)?.clone()))
    }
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
fn sea(near: LinearRgba, far: LinearRgba) -> Mesh {
    const SIDES: u32 = 72;
    // Radius, and how much of the horizon's colour has taken over.
    const RINGS: [(f32, f32); 8] =
        [(820.0, 0.0), (1300.0, 0.10), (2000.0, 0.30), (3200.0, 0.55), (5500.0, 0.78), (9000.0, 0.92), (15_000.0, 0.98), (30_000.0, 1.0)];
    let (mut pos, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for (k, (r, t)) in RINGS.into_iter().enumerate() {
        for i in 0..SIDES {
            let a = i as f32 / SIDES as f32 * std::f32::consts::TAU;
            pos.push([a.cos() * r, 0.0, a.sin() * r]);
            let c = near.mix(&far, t);
            col.push([c.red, c.green, c.blue, 1.0]);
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
fn rim(c: LinearRgba, thick: f32) -> Mesh {
    const N: u32 = 64;
    const R: f32 = 3300.0;
    let rows = [(-420.0, 0.75), (-20.0, 1.0), (60.0, 0.92), (180.0, 0.55), (360.0, 0.20), (620.0, 0.0)];
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for (y, a) in rows {
        for k in 0..=N {
            let (s, co) = (k as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
            pos.push([s * R, y, co * R]);
            col.push([c.red, c.green, c.blue, a * thick]);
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
    args: Res<Args>,
    settings: Res<Settings>,
    city: Res<CityRes>,
) {
    let around = &Panorama::new(&city.city);
    let mut cubes: Vec<Image> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..12).map(|i| s.spawn(move || {
            let (size, purpose) = [(512, Use::Painted), (512, Use::Backdrop), (512, Use::Light), (128, Use::Light)][i / 3];
            let t = preset(i % 3);
            let day = Daylight { sun: l_rgb(t.sun_color) * t.sun_lux / (std::f32::consts::PI * t.env), lamps: t.windows * 1000.0 / t.env * 0.55, lit: t.mirror.4 };
            sky_cubemap(&t.sky, size, purpose, (i / 3 == 2).then_some((around, day)))
        })).collect();
        jobs.into_iter().map(|j| j.join().expect("sky thread")).collect()
    });
    let open = cubes.split_off(9).into_iter().map(|c| images.add(c)).collect();
    let lights = cubes.split_off(6).into_iter().map(|c| images.add(c)).collect();
    let backdrops = cubes.split_off(3).into_iter().map(|c| images.add(c)).collect();
    let painted = cubes.into_iter().map(|c| images.add(c)).collect();
    commands.insert_resource(Skies { images: painted, backdrops, lights, open, current: args.time.unwrap_or(settings.player.time_of_day) });
    commands.spawn((
        Sun,
        DirectionalLight { shadow_maps_enabled: true, shadow_depth_bias: 0.04, shadow_normal_bias: 2.4, ..default() },
        SunDisk { angular_size: 0.012, intensity: 1.0 },
        Transform::default(),
    ));
    commands.spawn((Planet, Atmosphere::earth(media.add(ScatteringMedium::earth(256, 256)))));
    // The city is an island. Water carries the view on to the horizon.
    commands.spawn((
        Sea,
        Mesh3d(meshes.add(sea(LinearRgba::BLACK, LinearRgba::BLACK))),
        MeshMaterial3d(mats.add(StandardMaterial { unlit: true, fog_enabled: false, ..default() })),
        Transform::from_xyz(0.0, -1.5, 0.0),
        NotShadowCaster,
        NoFrustumCulling,
    ));
    commands.spawn((
        Rim,
        Mesh3d(meshes.add(rim(LinearRgba::BLACK, 0.0))),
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

pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>, mut skies: ResMut<Skies>, mut settings: ResMut<Settings>, args: Res<Args>, focus: Res<crate::player::Focus>) {
    if focus.game && settings.binds.just_pressed(Action::LightingCycle, &keys, &mouse) {
        skies.current = (skies.current + 1) % 3;
        settings.player.time_of_day = skies.current;
        crate::menu::save(&settings, &args);
    }
}

/// Apply the current time of day whenever it, the camera or the quality is new.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    mut commands: Commands,
    skies: Res<Skies>,
    quality: Res<Quality>,
    fresh: Query<(), Or<(Added<MainCamera>, Added<Lens>)>>,
    (camera, lens): (Query<Entity, With<MainCamera>>, Query<Entity, With<Lens>>),
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut mist: Query<(&mut FogVolume, &mut Visibility), With<Mist>>,
    (settings, args, able): (Res<Settings>, Res<Args>, Res<Able>),
    mats: Res<CityMaterials>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut facades: ResMut<Assets<FacadeMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut water: Query<&mut Mesh3d, (With<Sea>, Without<Rim>)>,
    mut edge: Query<&mut Mesh3d, With<Rim>>,
) {
    if !skies.is_changed() && fresh.is_empty() {
        return;
    }
    let t = preset(skies.current);
    let real = quality.atmosphere;
    let night = skies.current == 2;
    if let Ok((mut l, mut tf)) = sun.single_mut() {
        // The atmosphere tints sunlight by itself; the moon is ours either way.
        l.color = if real && skies.current < 2 { Color::WHITE } else { t.sun_color };
        l.illuminance = if real { t.space_lux } else { t.sun_lux };
        *tf = Transform::IDENTITY.looking_to(-t.sky.sun_dir, Vec3::Y);
    }
    for (mut m, mut v) in &mut mist {
        *v = if quality.shafts.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        m.fog_color = t.mist.0;
        m.density_factor = t.mist.1;
        m.scattering = 0.55;
        // Mist, not smoke: it glows with the light it catches.
        m.absorption = 0.0;
        m.scattering_asymmetry = 0.35;
        m.light_intensity = t.mist.2;
    }
    for mut m in &mut water {
        m.0 = meshes.add(sea(t.sea.0, t.sea.1));
    }
    for mut m in &mut edge {
        m.0 = meshes.add(rim(t.rim.0, t.rim.1));
    }
    let image = skies.images[skies.current].clone();
    // By night the painted glow and stars are the sky; moonlit air adds to it.
    let (seen, bright) = if real && !night { (skies.backdrops[skies.current].clone(), t.backdrop) } else { (image.clone(), t.sky_brightness) };
    for e in &camera {
        if let Some(steps) = quality.shafts {
            commands.entity(e).insert(VolumetricFog {
                step_count: steps,
                ambient_color: t.mist.0,
                ambient_intensity: if night { 0.010 } else { 0.035 },
                jitter: 0.6,
            });
        }
        // Dropping the old result makes Bevy filter the new sky.
        commands.entity(e).remove::<EnvironmentMapLight>().insert((
            Skybox { image: Some(seen.clone()), brightness: bright, ..default() },
            GeneratedEnvironmentMapLight { environment_map: skies.lights[skies.current].clone(), intensity: t.env, ..default() },
            DistanceFog {
                // The atmosphere brings its own blue distance; keep a touch of
                // haze so the far skyline still falls away.
                color: t.fog,
                directional_light_color: t.fog_sun,
                directional_light_exponent: 24.0,
                falloff: FogFalloff::from_visibility_squared(if real { t.haze * 1.35 } else { t.haze }),
            },
        ));
    }
    for e in &lens {
        commands.entity(e).insert((
            Bloom { intensity: t.bloom, ..Bloom::NATURAL },
            ColorGrading {
                global: ColorGradingGlobal { temperature: t.grade.0, post_saturation: t.grade.1, ..default() },
                // The same for all three: where shadows end Bevy 0.20 mixes in the
                // highlights by mistake, and any difference draws a hard edge there.
                shadows: ColorGradingSection { contrast: t.grade.2, ..default() },
                midtones: ColorGradingSection { contrast: t.grade.2, ..default() },
                highlights: ColorGradingSection { contrast: t.grade.2, ..default() },
            },
        ));
    }
    for (look, handle) in &mats.plain {
        let Some(mut m) = assets.get_mut(handle) else { continue };
        m.emissive = if let Some(c) = neon_color(*look) {
            c * t.neon
        } else if let Some(c) = cue_color(*look) {
            c * t.cue
        } else if *look == Look::Sign {
            // Back-lit after dark, plain print by day.
            LinearRgba::WHITE * (t.windows * 1.1)
        } else if *look == Look::Skylight {
            // Shops and halls have their lights on at any hour.
            LinearRgba::WHITE * (t.windows * 1.3).max(0.60)
        } else {
            if *look == Look::Pool {
                // Path traced light comes from the lamps themselves.
                let k = if lighting(&settings, &args, *able) == Lighting::PathTraced { 0.0 } else { [0.0, 0.12, 0.70][skies.current] };
                m.base_color = Color::LinearRgba(LinearRgba::rgb(0.58, 0.36, 0.18) * k);
            }
            continue;
        };
        m.emissive.alpha = 1.0;
    }
    let mip = (quality.texture as f32 / 8.0).log2();
    let (top, low, glint, city, lit) = t.mirror;
    let sun = t.sky.sun;
    for (look, handle) in &mats.facades {
        let Some(mut m) = facades.get_mut(handle) else { continue };
        let floor = look.floor();
        m.base.emissive = if floor.is_some() { LinearRgba::BLACK } else { LinearRgba::WHITE * t.windows };
        m.extension.scene = Scene {
            power: Vec4::new(t.windows * 1.5 + 0.10, t.indoors, mip, floor.unwrap_or(0.0)),
            sky_top: top.extend(0.0),
            sky_low: low.extend(0.0),
            sun: t.sky.sun_dir.extend(glint),
            sun_color: sun.extend(0.0),
            city: city.extend(lit),
        };
    }
}

/// Bevy re-filters a generated environment map every frame. Ours only changes
/// with the time of day, so once it has surely been filtered (shaders may still
/// be compiling at first) the generator goes and its result stays.
pub fn settle(
    mut commands: Commands,
    q: Query<Entity, (With<GeneratedEnvironmentMapLight>, With<EnvironmentMapLight>)>,
    skies: Res<Skies>,
    time: Res<Time<Real>>,
    mut age: Local<f32>,
) {
    if skies.is_changed() {
        *age = 0.0;
    }
    *age += time.delta_secs().min(0.05);
    if *age > 5.0 {
        for e in &q {
            commands.entity(e).remove::<GeneratedEnvironmentMapLight>();
        }
    }
}
