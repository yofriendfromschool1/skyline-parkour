//! Sun, sky, fog and the three times of day.

use crate::args::{Args, Settings};
use crate::city_view::{CityMaterials, Look, cue_color, neon_color};
use crate::player::MainCamera;
use crate::textures::{SkyLook, sky_cubemap};
use bevy::light::{CascadeShadowConfigBuilder, EnvironmentMapLight, GeneratedEnvironmentMapLight, Skybox};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

pub const NAMES: [&str; 3] = ["Day", "Sunset", "Neon Night"];

struct TimeOfDay {
    sky: SkyLook,
    sky_brightness: f32,
    env: f32,
    sun_color: Color,
    sun_lux: f32,
    fog: Color,
    fog_sun: Color,
    /// Distance at which contrast is nearly gone.
    haze: f32,
    windows: f32,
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
            env: 1500.0,
            sun_color: Color::srgb(1.0, 0.955, 0.87),
            sun_lux: 8_600.0,
            fog: Color::srgb(0.60, 0.76, 0.91),
            fog_sun: Color::srgba(1.0, 0.95, 0.85, 0.35),
            haze: 4200.0,
            windows: 0.0,
            neon: 4.0,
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
            env: 1050.0,
            sun_color: Color::srgb(1.0, 0.62, 0.33),
            sun_lux: 7_800.0,
            fog: Color::srgb(0.74, 0.43, 0.33),
            fog_sun: Color::srgba(1.0, 0.62, 0.28, 0.8),
            haze: 2600.0,
            windows: 0.75,
            neon: 5.0,
            cue: 0.30,
            bloom: 0.13,
        },
        _ => TimeOfDay {
            sky: SkyLook {
                zenith: Vec3::new(0.012, 0.018, 0.06),
                horizon: Vec3::new(0.11, 0.075, 0.23),
                below: Vec3::new(0.06, 0.05, 0.13),
                sun_dir: dir(120.0, 38.0),
                sun: Vec3::new(0.62, 0.74, 1.0),
                halo: Vec2::new(0.10, 180.0),
                cloud: Vec3::new(0.085, 0.07, 0.15),
                cover: 0.42,
                stars: 1.0,
                city_glow: Vec3::new(0.34, 0.09, 0.30),
            },
            sky_brightness: 1000.0,
            env: 1150.0,
            sun_color: Color::srgb(0.60, 0.72, 1.0),
            sun_lux: 900.0,
            fog: Color::srgb(0.17, 0.11, 0.30),
            fog_sun: Color::srgba(0.5, 0.6, 1.0, 0.08),
            haze: 2000.0,
            windows: 2.5,
            neon: 7.0,
            cue: 0.85,
            bloom: 0.17,
        },
    }
}

#[derive(Resource)]
pub struct Skies {
    images: Vec<Handle<Image>>,
    pub current: usize,
}

#[derive(Component)]
pub struct Sun;

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, args: Res<Args>, settings: Res<Settings>) {
    let cubes: Vec<Image> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..3).map(|i| s.spawn(move || sky_cubemap(&preset(i).sky, 512))).collect();
        jobs.into_iter().map(|j| j.join().expect("sky thread")).collect()
    });
    let images = cubes.into_iter().map(|c| images.add(c)).collect();
    commands.insert_resource(Skies { images, current: args.time.unwrap_or(settings.time) });
    commands.spawn((
        Sun,
        DirectionalLight {
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            shadow_depth_bias: 0.06,
            shadow_normal_bias: 3.4,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 0.1,
            maximum_distance: 420.0,
            first_cascade_far_bound: 18.0,
            overlap_proportion: 0.15,
        }
        .build(),
        Transform::default(),
    ));
}

pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mut skies: ResMut<Skies>, mut settings: ResMut<Settings>) {
    if keys.just_pressed(KeyCode::F2) {
        skies.current = (skies.current + 1) % 3;
        settings.time = skies.current;
    }
}

/// Apply the current preset whenever it, or the camera, is new.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    mut commands: Commands,
    skies: Res<Skies>,
    fresh: Query<(), Added<MainCamera>>,
    camera: Query<Entity, With<MainCamera>>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mats: Res<CityMaterials>,
    mut assets: ResMut<Assets<StandardMaterial>>,
) {
    if !skies.is_changed() && fresh.is_empty() {
        return;
    }
    let t = preset(skies.current);
    if let Ok((mut l, mut tf)) = sun.single_mut() {
        l.color = t.sun_color;
        l.illuminance = t.sun_lux;
        *tf = Transform::IDENTITY.looking_to(-t.sky.sun_dir, Vec3::Y);
    }
    let image = skies.images[skies.current].clone();
    for e in &camera {
        // Dropping the old result makes Bevy filter the new sky.
        commands.entity(e).remove::<EnvironmentMapLight>().insert((
            Skybox { image: Some(image.clone()), brightness: t.sky_brightness, ..default() },
            GeneratedEnvironmentMapLight { environment_map: image.clone(), intensity: t.env, ..default() },
            DistanceFog {
                color: t.fog,
                directional_light_color: t.fog_sun,
                directional_light_exponent: 24.0,
                falloff: FogFalloff::from_visibility_squared(t.haze),
            },
            Bloom { intensity: t.bloom, ..Bloom::NATURAL },
        ));
    }
    for (look, handle) in &mats.0 {
        let Some(mut m) = assets.get_mut(handle) else { continue };
        if let Some(c) = neon_color(*look) {
            m.emissive = c * t.neon;
            m.emissive.alpha = 1.0;
        } else if let Some(c) = cue_color(*look) {
            m.emissive = c * t.cue;
            m.emissive.alpha = 1.0;
        } else if matches!(look, Look::Concrete | Look::Glass | Look::Brick | Look::Panel) {
            m.emissive = LinearRgba::rgb(1.0, 1.0, 1.0) * t.windows;
            m.emissive.alpha = 1.0;
        }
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
