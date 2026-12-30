//! The studio the runner stands in while being dressed: a dark, seamless ground that curves
//! up behind them, a warm lamp ahead and two cool ones behind that draw their outline.
//!
//! It turns with the camera, so the light is as good from every side. It throws no shadow
//! and no ray finds it: whoever stands in it is lit by the hour of the day as well.

use crate::loadout_ui::Slot;
use crate::player::{MainCamera, Player};
use crate::rays::NotForRays;
use crate::sky::Skies;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::post_process::auto_exposure::AutoExposure;
use bevy::prelude::*;

/// Everything of the studio.
#[derive(Component)]
pub struct Set;

/// The ground and what it curves up into.
#[derive(Component)]
pub struct Cove;

/// One of the lamps: where it hangs as the camera sees it, from the chest, and how bright.
#[derive(Component)]
pub struct Lamp {
    at: Vec3,
    lumens: f32,
}

/// How far behind the runner it curves up, metres.
const BEHIND: f32 = 0.75;
const BEND: f32 = 1.1;

/// The cove as one sheet, toward the camera along +Z: colours from the glow behind the
/// runner to the dark of its edges.
fn cove() -> Mesh {
    const ACROSS: usize = 48;
    // Along the ground, round the bend and up: height, depth, normal.
    let mut line: Vec<(f32, f32, Vec2)> = (0..=26).map(|k| (0.0, 7.5 - (7.5 + BEHIND) * k as f32 / 26.0, Vec2::Y)).collect();
    line.extend((1..=20).map(|k| {
        let (s, c) = (k as f32 / 20.0 * std::f32::consts::FRAC_PI_2).sin_cos();
        (BEND - BEND * c, -BEHIND - BEND * s, Vec2::new(s, c))
    }));
    line.extend((1..=14).map(|k| (BEND + k as f32 * 0.35, -BEHIND - BEND, Vec2::X)));
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for (n, (y, z, turned)) in line.iter().enumerate() {
        for k in 0..=ACROSS {
            let x = (k as f32 / ACROSS as f32 - 0.5) * 18.0;
            pos.push([x, *y, *z]);
            nor.push([0.0, turned.y, turned.x]);
            uv.push([x, *y + *z]);
            // A soft pool of light at chest height behind them, and one they stand in.
            let glow = (-(Vec2::new(x * 0.55, *y - 1.25)).length_squared() / 1.15).exp() * turned.x;
            let pool = (-(Vec2::new(x, *z)).length_squared() / 1.8).exp() * turned.y;
            let c = Vec3::new(0.020, 0.024, 0.030) + Vec3::new(0.070, 0.092, 0.122) * glow + Vec3::new(0.045, 0.050, 0.058) * pool;
            col.push([c.x, c.y, c.z, 1.0]);
            if n > 0 && k > 0 {
                let i = (n * (ACROSS + 1) + k) as u32;
                let w = (ACROSS + 1) as u32;
                idx.extend([i - w - 1, i - w, i, i - w - 1, i, i - 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// Kept from one visit to the next.
#[derive(Default)]
pub struct Stock(Option<(Handle<Mesh>, Handle<StandardMaterial>)>);

/// Put it up while somebody is being dressed, turn it with the camera, and take it down.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn attend(
    mut commands: Commands,
    player: Res<Player>,
    skies: Option<Res<Skies>>,
    (mut meshes, mut mats): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    cam: Query<&Transform, (With<MainCamera>, Without<Set>)>,
    all: Query<Entity, With<Set>>,
    mut coves: Query<&mut Transform, (With<Cove>, With<Set>, Without<Lamp>)>,
    mut lamps: Query<(&Lamp, &mut Transform, &mut PointLight), (With<Set>, Without<Cove>)>,
    mut eye: Query<&mut AutoExposure>,
    mut stock: Local<Stock>,
    mut held: Local<bool>,
) {
    let Some(stage) = &player.showroom else {
        if *held {
            *held = false;
            all.iter().for_each(|e| commands.entity(e).try_despawn());
            // The eye may get used to the light again.
            for mut a in &mut eye {
                (a.speed_brighten, a.speed_darken) = crate::rays::GETS_USED;
            }
        }
        return;
    };
    let Ok(cam) = cam.single() else { return };
    // A dark room must not look like dusk to it.
    for mut a in &mut eye {
        if a.speed_brighten != 0.0 {
            (a.speed_brighten, a.speed_darken) = (0.0, 0.0);
        }
    }
    let feet = player.sim.pos;
    let chest = feet + Vec3::Y * 1.15;
    let (yaw, ..) = cam.rotation.to_euler(EulerRot::YXZ);
    let turn = Quat::from_rotation_y(yaw);
    let ground = Transform::from_translation(feet + Vec3::Y * 0.004).with_rotation(turn);
    // Never outshone by the sun, and not glaring at night.
    let day = skies.map_or(1.0, |s| s.daylight()) * 0.55 + 0.45;
    if !*held {
        *held = true;
        let (mesh, mat) = stock.0.get_or_insert_with(|| {
            // Lit by its own colours alone: `emissive` takes those of the corners, too.
            (meshes.add(cove()), mats.add(StandardMaterial { base_color: Color::WHITE, unlit: true, fog_enabled: false, cull_mode: None, ..default() }))
        });
        commands.spawn((Set, Cove, Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), ground, NotShadowCaster, NotForRays));
        for (at, lumens, c) in [
            // Ahead and above, from the side; two from behind; and a little from below.
            (Vec3::new(1.35, 1.25, 2.1), 330_000.0, Color::srgb(1.0, 0.93, 0.84)),
            (Vec3::new(-1.35, 0.95, -0.95), 430_000.0, Color::srgb(0.66, 0.84, 1.0)),
            (Vec3::new(1.55, 0.75, -0.95), 330_000.0, Color::srgb(0.74, 0.88, 1.0)),
        ] {
            commands.spawn((Set, Lamp { at, lumens }, PointLight { color: c, intensity: lumens * day, range: 9.0, radius: 0.12, ..default() }, Transform::from_translation(chest + turn * at)));
        }
        return;
    }
    for mut t in &mut coves {
        *t = ground;
    }
    // The lamps come down to whatever is being looked at.
    let low = match stage.slot {
        Some(Slot::RightLeg | Slot::LeftLeg) => -0.55,
        _ => 0.0,
    };
    for (l, mut t, mut p) in &mut lamps {
        let want = chest + Vec3::Y * low + turn * l.at;
        t.translation = t.translation.lerp(want, 0.12);
        p.intensity = l.lumens * day;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_is_flat_where_they_stand_and_rises_behind() {
        let m = cove();
        let p = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        assert!(p.iter().filter(|p| p[2] > -0.7).all(|p| p[1] == 0.0));
        assert!(p.iter().any(|p| p[1] > 5.0) && p.iter().all(|p| p[2] >= -BEHIND - BEND - 1e-3));
    }
}
