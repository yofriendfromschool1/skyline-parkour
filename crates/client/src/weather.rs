//! What falls from the sky: rain, snow, and lightning with its thunder.

use crate::audio::{Sfx, Sounds, play};
use crate::collision::AvianWorld;
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::room::Room;
use crate::settings::{Preset, Settings};
use crate::sky::{Skies, Struck};
use bevy::asset::{RenderAssetUsages, embedded_asset};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use shared::climate::Strike;
use shared::rng::Rng;
use shared::world::CollisionWorld;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
struct FallingUniform {
    way: Vec4,
    size: Vec4,
    light: Vec4,
    shape: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Falling {
    #[uniform(0)]
    f: FallingUniform,
}

impl Material for Falling {
    fn vertex_shader() -> ShaderRef {
        "embedded://client/falling.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://client/falling.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1)])?];
        d.primitive.cull_mode = None;
        Ok(())
    }
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "falling.wesl");
        app.add_plugins(MaterialPlugin::<Falling>::default());
    }
}

/// Drops by the thousand: rain, then snow.
#[derive(Component)]
pub struct Shower {
    snow: bool,
}

/// A stroke of lightning in the sky, and how long it stays.
#[derive(Component)]
pub struct Bolt {
    strike: Strike,
}

/// As many as the box can hold; how many there are is up to the weather.
const DROPS: usize = 16_000;

fn swarm() -> Mesh {
    let mut r = Rng::new(0x5EA);
    let (mut pos, mut nor, mut idx) = (Vec::with_capacity(DROPS * 4), Vec::with_capacity(DROPS * 4), Vec::with_capacity(DROPS * 6));
    for k in 0..DROPS as u32 {
        let place = [r.f(), r.f(), r.f()];
        let own = r.f();
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            pos.push(place);
            nor.push([x, y, own]);
        }
        idx.extend([k * 4, k * 4 + 1, k * 4 + 2, k * 4, k * 4 + 2, k * 4 + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor).with_inserted_indices(Indices::U32(idx))
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<Falling>>) {
    let mesh = meshes.add(swarm());
    for snow in [false, true] {
        commands.spawn((Shower { snow }, Mesh3d(mesh.clone()), MeshMaterial3d(mats.add(Falling::default())), Transform::default(), Visibility::Hidden, NoFrustumCulling, NotShadowCaster));
    }
}

/// Which way the wind blows, metres a second at its strongest.
const GALE: Vec3 = Vec3::new(9.0, 0.0, -5.0);

/// Let it fall as hard as it does just now, in the light there is.
pub fn fall(
    (room, skies, quality, scale): (Res<Room>, Res<Skies>, Res<Quality>, Res<crate::upscale::Scale>),
    camera: Query<&GlobalTransform, With<MainCamera>>,
    world: AvianWorld,
    mut showers: Query<(&Shower, &MeshMaterial3d<Falling>, &mut Visibility, &mut Transform)>,
    mut mats: ResMut<Assets<Falling>>,
    (mut under, time, player): (Local<f32>, Res<Time>, Res<crate::player::Player>),
) {
    let Ok(cam) = camera.single().map(|c| c.translation()) else { return };
    let falls = room.air.rain.max(room.air.snow) > 0.004;
    // Under a roof it stays outside.
    let covered = falls && world.cast_ray(cam, Vec3::Y, 60.0).is_some();
    *under += (covered as u8 as f32 - *under) * (1.0 - (-6.0 * time.delta_secs()).exp());
    let some = match quality.preset {
        Preset::Low => 0.22,
        Preset::Medium => 0.45,
        Preset::High => 0.75,
        Preset::Ultra => 1.0,
    };
    let wind = GALE * room.air.wind;
    // Whatever blends pictures over time shows a drop in one of them only, and so only a
    // share of its light. It gets that much more.
    let boost = if scale.0.kind == crate::settings::Upscaling::Dlss { 3.0 } else if quality.taa { 5.0 } else { 1.0 };
    let light = skies.falling() * boost;
    for (s, h, mut v, mut tf) in &mut showers {
        // Nor does it fall in the studio.
        let much = if player.showroom.is_some() { 0.0 } else if s.snow { room.air.snow } else { room.air.rain };
        v.set_if_neq(if much > 0.004 { Visibility::Inherited } else { Visibility::Hidden });
        if much <= 0.004 {
            continue;
        }
        tf.translation = cam;
        let Some(mut m) = mats.get_mut(h) else { continue };
        let near = 1.1 + 7.0 * *under;
        // Whole boxes fallen through cannot be told from none, which keeps numbers small.
        m.f = if s.snow {
            let size = Vec3::new(38.0, 26.0, 38.0);
            FallingUniform { way: (wind * 0.42 - Vec3::Y * 1.55).extend((room.clock % 4096.0) as f32), size: size.extend(1.0), light: (light * 1.1).extend(0.92), shape: Vec4::new(0.0, 0.021, near, some * much) }
        } else {
            let size = Vec3::new(34.0, 30.0, 34.0);
            let gust = 1.0 + 0.22 * ((room.clock * 0.37).sin() as f32 + (room.clock * 0.83).sin() as f32 * 0.5) * room.air.wind;
            FallingUniform { way: (wind * gust - Vec3::Y * 21.0).extend((room.clock % 4096.0) as f32), size: size.extend(0.0), light: (light * 1.25).extend(0.42 + 0.14 * much), shape: Vec4::new(0.42, 0.0056, near, some * (0.25 + 0.75 * much)) }
        };
    }
}

/// A jagged way down from the clouds with a few arms, as ribbons that face the eye.
fn bolt(s: &Strike, foot: Vec3, eye: Vec3) -> Mesh {
    let mut r = Rng::new(s.seed as u64 ^ 0xB017);
    let (mut pos, mut col, mut idx): (Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>) = default();
    let side = (foot - eye).with_y(0.0).cross(Vec3::Y).normalize_or(Vec3::X);
    let mut arm = |from: Vec3, to: Vec3, wide: f32, bright: f32, r: &mut Rng| -> Vec<Vec3> {
        let n = ((from.distance(to) / 26.0) as usize).clamp(4, 60);
        let mut way = Vec::with_capacity(n + 1);
        let mut off = Vec2::ZERO;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            off = off * 0.72 + Vec2::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0)) * from.distance(to) * 0.028;
            way.push(from.lerp(to, t) + side * off.x * (1.0 - t * t) + Vec3::Y * off.y * 0.4 * (1.0 - t));
        }
        // A core, and a glow around it.
        for (w, c) in [(wide, 1.0), (wide * 7.0, 0.085)] {
            for (k, p) in way.iter().enumerate() {
                let slim = 1.0 - 0.6 * k as f32 / n as f32;
                for e in [-1.0, 1.0] {
                    pos.push((*p + side * e * w * slim).to_array());
                    // Bright in the middle would take a third row; a narrow ribbon does.
                    col.push([0.72 * bright * c, 0.82 * bright * c, 1.0 * bright * c, 1.0]);
                }
                if k > 0 {
                    let b = pos.len() as u32 - 4;
                    idx.extend([b, b + 1, b + 2, b + 1, b + 3, b + 2]);
                }
            }
        }
        way
    };
    let top = foot + Vec3::new(r.range(-160.0, 160.0), 1350.0, r.range(-160.0, 160.0));
    let wide = 0.55 + s.far * 0.0011;
    let main = arm(top, foot, wide, 26.0, &mut r);
    for _ in 0..5 {
        let from = main[(main.len() as f32 * r.range(0.15, 0.75)) as usize];
        let to = from + side * r.range(-1.0, 1.0) * 330.0 - Vec3::Y * r.range(120.0, 420.0);
        arm(from, to.with_y(to.y.max(30.0)), wide * 0.42, 11.0, &mut r);
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// Strokes that have just struck light up the sky; their thunder is on its way.
pub fn strike(
    mut commands: Commands,
    room: Res<Room>,
    (mut skies, mut struck): (ResMut<Skies>, ResMut<Struck>),
    camera: Query<&GlobalTransform, With<MainCamera>>,
    bolts: Query<(Entity, &Bolt, &MeshMaterial3d<StandardMaterial>)>,
    (mut meshes, mut mats): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    (sounds, settings): (Option<Res<Sounds>>, Res<Settings>),
    (mut last, mut coming): (Local<Option<f64>>, Local<Vec<Strike>>),
) {
    let now = room.clock;
    let from = last.replace(now).unwrap_or(now - 0.4);
    let eye = camera.single().map_or(Vec3::ZERO, |c| c.translation());
    // After a jump of the clock only what is new counts.
    if (0.0..2.0).contains(&(now - from)) {
        for s in room.climate.strikes(room.seed(), from, now) {
            let way = Vec3::new(s.bearing.sin(), 0.0, s.bearing.cos());
            let foot = (eye + way * s.far).with_y(12.0);
            struck.0 = way * 0.72 + Vec3::Y * 0.70;
            // Those further off light the clouds from within, and no bolt is seen.
            if s.far < 1500.0 {
                let glow = mats.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, fog_enabled: false, ..default() });
                commands.spawn((Bolt { strike: s }, Mesh3d(meshes.add(bolt(&s, foot, eye))), MeshMaterial3d(glow), Transform::default(), NoFrustumCulling, NotShadowCaster, crate::rays::NotForRays));
            }
            coming.push(s);
        }
    } else {
        coming.clear();
    }
    let mut glare = 0.0f32;
    coming.retain(|s| {
        glare = glare.max(s.glare((now - s.at) as f32));
        let heard = now >= s.heard();
        if heard && let Some(sounds) = &sounds {
            // Near ones crack, far ones roll.
            let near = (1.0 - s.far / 1600.0).clamp(0.0, 1.0);
            let v = settings.audio.master * settings.audio.sfx;
            play(&mut commands, sounds, Sfx::Thunder, v * (0.45 + 0.65 * near), 0.72 + 0.30 * near);
            if near > 0.45 {
                play(&mut commands, sounds, Sfx::Crack, v * near, 0.9 + 0.2 * near);
            }
        }
        !heard || now - s.at < 1.0
    });
    if skies.glare != glare {
        skies.glare = glare;
    }
    for (e, b, h) in &bolts {
        let t = (now - b.strike.at) as f32;
        if !(0.0..0.55).contains(&t) {
            commands.entity(e).despawn();
        } else if let Some(mut m) = mats.get_mut(h) {
            m.base_color = Color::LinearRgba(LinearRgba::WHITE * (b.strike.glare(t) * 1.3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bolt_comes_down_where_it_strikes() {
        let s = Strike { at: 0.0, bearing: 0.0, far: 700.0, seed: 5 };
        let foot = Vec3::new(0.0, 12.0, 700.0);
        let m = bolt(&s, foot, Vec3::new(0.0, 60.0, 0.0));
        let bevy::mesh::VertexAttributeValues::Float32x3(p) = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() else { panic!() };
        let low = p.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let high = p.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!((0.0..40.0).contains(&low) && high > 1300.0, "{low} {high}");
        assert!(p.iter().any(|p| Vec3::from(*p).distance(foot) < 12.0));
        // Never the same twice.
        let other = bolt(&Strike { seed: 6, ..s }, foot, Vec3::ZERO);
        assert!(other.count_vertices() != m.count_vertices() || format!("{:?}", other.attribute(Mesh::ATTRIBUTE_POSITION)) != format!("{:?}", m.attribute(Mesh::ATTRIBUTE_POSITION)));
    }
}
