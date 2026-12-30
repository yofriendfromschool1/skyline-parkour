//! Client visuals & HUD for **Floor Is Lava**:
//! - Animated procedural molten magma plane (`lava.wesl`) rising smoothly across the 650×650 m bowl.
//! - 64 pooled rising glowing ember quads + warm orange underglow `PointLight`.
//! - Tall 3D Summit Beacon (light pillar + pulsing apex orb + halo ring) on top of the 285 m tower.
//! - Razor-clear screen-space **Summit Dot** indicator with live distance (m) & height margin above lava.
//! - Periodic low-frequency rumble SFX (`Sfx::LavaRumble`) when lava closes in within 50 m below.
//!
//! Every spawned 3D entity carries `(CityPart, LavaPart, NotForRays, NotShadowCaster)` so leaving
//! Floor Is Lava or running `--soak 50` frees 100% of resources cleanly with flat VRAM.

use crate::audio::{self, Sfx, Sounds};
use crate::city_view::{CityPart, CityRes};
use crate::hud::text;
use crate::modes_client::ActiveMode;
use crate::player::{MainCamera, Player};
use crate::rays::NotForRays;
use crate::session::Session;
use crate::settings::Settings;
use crate::ui::{AMBER, ONE_LINE, PALE, RED};
use bevy::asset::embedded_asset;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use shared::modes::{LavaPhase, SnapKind, SnapPhase};

const EMBER_COUNT: usize = 64;

#[derive(Component)]
pub struct LavaPart;

#[derive(Component)]
struct LavaPlane;

#[derive(Component)]
struct LavaGlowLight;

#[derive(Component)]
struct LavaEmber {
    phase: f32,
    speed: f32,
    ox: f32,
    oz: f32,
}

#[derive(Component)]
struct SummitOrb;

#[derive(Component)]
struct SummitRing;

#[derive(Component)]
struct SummitDot;

#[derive(Component)]
struct SummitDotLabel;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct LavaUniform {
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct LavaMaterial {
    #[uniform(0)]
    pub uniform: LavaUniform,
}

impl Material for LavaMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://client/lava.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Resource, Default)]
pub(crate) struct LavaRig {
    active_for: Option<u64>,
    mat: Option<Handle<LavaMaterial>>,
    rumble_cd: f32,
    clock: f32,
}

pub struct LavaPlugin;

impl Plugin for LavaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "lava.wesl");
        app.add_plugins(MaterialPlugin::<LavaMaterial>::default())
            .init_resource::<LavaRig>()
            .add_systems(Startup, spawn_summit_dot_hud)
            .add_systems(Update, (update_lava_and_beacon, update_summit_dot_hud));
    }
}

fn spawn_summit_dot_hud(mut commands: Commands) {
    commands
        .spawn((
            SummitDot,
            GlobalZIndex(3),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2),
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            // Crisp bright diamond/dot beacon marker.
            p.spawn((
                Node {
                    width: px(16),
                    height: px(16),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(8)),
                    ..default()
                },
                BackgroundColor(Color::srgb(1.0, 0.90, 0.25)),
                BorderColor::all(Color::srgb(1.0, 0.32, 0.06)),
                Pickable::IGNORE,
            ));
            p.spawn((
                SummitDotLabel,
                Text::new("SUMMIT"),
                ONE_LINE,
                text(13.0, 700, PALE),
                BackgroundColor(Color::srgba(0.06, 0.02, 0.01, 0.72)),
                Pickable::IGNORE,
            ));
        });
}

/// Spawn or despawn the molten magma plane, embers, underglow light & 3D Summit Beacon
/// whenever the city enters or leaves a Floor Is Lava map.
pub(crate) fn sync_lava_world(
    mut commands: Commands,
    city: Res<CityRes>,
    mut rig: ResMut<LavaRig>,
    old: Query<Entity, With<LavaPart>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut lava_mats: ResMut<Assets<LavaMaterial>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    let want = city.city.is_lava_map.then_some(city.generation);
    if rig.active_for == want {
        return;
    }
    rig.active_for = want;
    rig.mat = None;
    for e in &old {
        commands.entity(e).try_despawn();
    }
    let Some(summit) = city.city.lava_summit.filter(|_| city.city.is_lava_map) else {
        return;
    };

    // 1. Vast molten magma plane covering the entire 650×650 m urban bowl.
    let mat = lava_mats.add(LavaMaterial {
        uniform: LavaUniform { params: Vec4::new(0.0, 1.0, 0.0, 0.0) },
    });
    rig.mat = Some(mat.clone());
    let plane_mesh = meshes.add(Plane3d::default().mesh().size(700.0, 700.0));
    commands.spawn((
        CityPart,
        LavaPart,
        LavaPlane,
        NotForRays,
        NotShadowCaster,
        Mesh3d(plane_mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(Vec3::new(0.0, shared::modes::LAVA_START_Y, 0.0)),
    ));

    // 2. Warm orange magma underglow light that rises below the runner.
    commands.spawn((
        CityPart,
        LavaPart,
        LavaGlowLight,
        NotForRays,
        PointLight {
            color: Color::srgb(1.0, 0.36, 0.07),
            intensity: 45_000_000.0,
            range: 340.0,
            radius: 18.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(Vec3::new(0.0, 8.0, 0.0)),
    ));

    // 3. 64 pooled rising ember quads drifting upward from the molten surface.
    let ember_mesh = meshes.add(Cuboid::new(0.32, 0.32, 0.32));
    let ember_mat = std_mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.55, 0.12),
        emissive: LinearRgba::rgb(6.5, 1.9, 0.25),
        unlit: true,
        ..default()
    });
    for i in 0..EMBER_COUNT {
        let a = i as f32 * 2.399_963;
        let r = 8.0 + (i as f32 / EMBER_COUNT as f32).sqrt() * 88.0;
        commands.spawn((
            CityPart,
            LavaPart,
            LavaEmber {
                phase: (i as f32 * 0.173) % 1.0,
                speed: 0.09 + (i % 7) as f32 * 0.018,
                ox: a.cos() * r,
                oz: a.sin() * r,
            },
            NotForRays,
            NotShadowCaster,
            Mesh3d(ember_mesh.clone()),
            MeshMaterial3d(ember_mat.clone()),
            Transform::from_translation(Vec3::new(a.cos() * r, 0.0, a.sin() * r)),
        ));
    }

    // 4. Dramatic 3D Summit Beacon at the exact highest point on top of the 285 m Apex Tower.
    let pillar_mesh = meshes.add(Cylinder::new(0.65, 95.0));
    let pillar_mat = std_mats.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.85, 0.22, 0.55),
        emissive: LinearRgba::rgb(4.2, 2.8, 0.45),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.spawn((
        CityPart,
        LavaPart,
        NotForRays,
        NotShadowCaster,
        Mesh3d(pillar_mesh),
        MeshMaterial3d(pillar_mat),
        Transform::from_translation(summit + Vec3::Y * 47.0),
    ));

    let orb_mesh = meshes.add(Sphere::new(1.55));
    let orb_mat = std_mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.94, 0.35),
        emissive: LinearRgba::rgb(8.0, 5.2, 0.85),
        unlit: true,
        ..default()
    });
    commands.spawn((
        CityPart,
        LavaPart,
        SummitOrb,
        NotForRays,
        NotShadowCaster,
        Mesh3d(orb_mesh),
        MeshMaterial3d(orb_mat),
        Transform::from_translation(summit),
    ));

    let ring_mesh = meshes.add(Torus::new(2.7, 3.1));
    let ring_mat = std_mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.45, 0.08),
        emissive: LinearRgba::rgb(5.5, 1.8, 0.15),
        unlit: true,
        ..default()
    });
    commands.spawn((
        CityPart,
        LavaPart,
        SummitRing,
        NotForRays,
        NotShadowCaster,
        Mesh3d(ring_mesh),
        MeshMaterial3d(ring_mat),
        Transform::from_translation(summit),
    ));
}

fn current_lava_y(active: &ActiveMode, session: &Session) -> (f32, bool) {
    if let Some(l) = &active.lava {
        return (l.lava_y, l.phase == LavaPhase::Rising);
    }
    if let Some(mp) = &session.mode_snapshot
        && mp.kind == SnapKind::FloorIsLava
    {
        return (mp.lava_y_cm as f32 / 100.0, mp.phase == SnapPhase::Active);
    }
    (shared::modes::LAVA_START_Y, false)
}

#[allow(clippy::too_many_arguments)]
fn update_lava_and_beacon(
    mut commands: Commands,
    time: Res<Time>,
    city: Res<CityRes>,
    active: Res<ActiveMode>,
    session: Res<Session>,
    player: Res<Player>,
    settings: Res<Settings>,
    sounds: Option<Res<Sounds>>,
    mut rig: ResMut<LavaRig>,
    mut lava_mats: ResMut<Assets<LavaMaterial>>,
    mut plane: Query<&mut Transform, (With<LavaPlane>, Without<LavaGlowLight>, Without<LavaEmber>, Without<SummitOrb>, Without<SummitRing>)>,
    mut glow: Query<&mut Transform, (With<LavaGlowLight>, Without<LavaPlane>, Without<LavaEmber>, Without<SummitOrb>, Without<SummitRing>)>,
    mut embers: Query<(&mut LavaEmber, &mut Transform), (Without<LavaPlane>, Without<LavaGlowLight>, Without<SummitOrb>, Without<SummitRing>)>,
    mut orb: Query<&mut Transform, (With<SummitOrb>, Without<LavaPlane>, Without<LavaGlowLight>, Without<LavaEmber>, Without<SummitRing>)>,
    mut ring: Query<&mut Transform, (With<SummitRing>, Without<LavaPlane>, Without<LavaGlowLight>, Without<LavaEmber>, Without<SummitOrb>)>,
) {
    if !city.city.is_lava_map {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    rig.clock += dt;
    let (lava_y, rising) = current_lava_y(&active, &session);

    if let Some(h) = &rig.mat
        && let Some(mut m) = lava_mats.get_mut(h)
    {
        m.uniform.params = Vec4::new(rig.clock, if rising { 1.15 } else { 0.85 }, (lava_y / 285.0).clamp(0.0, 1.0), 0.0);
    }
    for mut tf in &mut plane {
        tf.translation.y = lava_y;
    }
    for mut tf in &mut glow {
        tf.translation = Vec3::new(player.sim.pos.x * 0.4, lava_y + 16.0, player.sim.pos.z * 0.4);
    }
    for (mut e, mut tf) in &mut embers {
        e.phase = (e.phase + e.speed * dt) % 1.0;
        let wobble_x = (rig.clock * 1.4 + e.ox * 0.1).sin() * 2.2;
        let wobble_z = (rig.clock * 1.2 + e.oz * 0.1).cos() * 2.2;
        tf.translation = Vec3::new(
            player.sim.pos.x + e.ox * 0.65 + wobble_x,
            lava_y + 0.5 + e.phase * 42.0,
            player.sim.pos.z + e.oz * 0.65 + wobble_z,
        );
        let s = (1.0 - e.phase).clamp(0.15, 1.0) * (0.8 + 0.35 * (rig.clock * 6.0 + e.phase * 12.0).sin());
        tf.scale = Vec3::splat(s);
    }
    if let Some(summit) = city.city.lava_summit {
        for mut tf in &mut orb {
            tf.translation = summit + Vec3::Y * (rig.clock * 2.2).sin() * 0.65;
            let pulse = 1.0 + 0.14 * (rig.clock * 3.8).sin();
            tf.scale = Vec3::splat(pulse);
        }
        for mut tf in &mut ring {
            tf.translation = summit;
            tf.rotation = Quat::from_rotation_y(rig.clock * 1.1) * Quat::from_rotation_x(0.45);
        }
    }

    // Periodic low molten rumble when lava closes in within 50 m below the runner.
    let margin = player.sim.pos.y - lava_y;
    rig.rumble_cd = (rig.rumble_cd - dt).max(0.0);
    if rising && margin < 50.0 && rig.rumble_cd <= 0.0
        && let Some(s) = sounds.as_ref()
    {
        rig.rumble_cd = 2.6;
        let vol = ((50.0 - margin) / 50.0).clamp(0.25, 0.95) * settings.audio.master;
        audio::play(&mut commands, s, Sfx::LavaRumble, vol, 0.92 + 0.12 * (rig.clock.sin()));
    }
}

/// Project the glowing Summit Dot cleanly onto screen space (with edge clamping when off-screen),
/// showing live distance in meters and height margin above the rising molten lava.
fn update_summit_dot_hud(
    city: Res<CityRes>,
    active: Res<ActiveMode>,
    session: Res<Session>,
    player: Res<Player>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    windows: Query<&Window>,
    mut dot_q: Query<(&mut Visibility, &mut Node), With<SummitDot>>,
    mut label_q: Query<(&mut Text, &mut TextColor), With<SummitDotLabel>>,
) {
    let summit = city.city.lava_summit.filter(|_| city.city.is_lava_map);
    let Some(summit) = summit else {
        for (mut v, _) in &mut dot_q {
            v.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    let Ok((cam, cam_tf)) = cam_q.single() else { return };
    let Ok(win) = windows.single() else { return };
    let size = Vec2::new(win.width(), win.height()).max(Vec2::splat(64.0));
    let (lava_y, rising) = current_lava_y(&active, &session);
    let dist = player.sim.pos.distance(summit);
    let margin = player.sim.pos.y - lava_y;

    let forward = cam_tf.forward();
    let to_sum = (summit - cam_tf.translation()).normalize_or(Vec3::Y);
    let screen = match cam.world_to_viewport(cam_tf, summit) {
        Ok(p) if to_sum.dot(*forward) > 0.0 => p,
        _ => {
            // Clamp cleanly onto the viewport border pointing toward the summit.
            let right = cam_tf.right();
            let up = cam_tf.up();
            let sx = to_sum.dot(*right);
            let sy = -to_sum.dot(*up);
            let dir = Vec2::new(sx, sy).normalize_or(Vec2::NEG_Y);
            size * 0.5 + dir * (size.min_element() * 0.42)
        }
    };
    // The match banner has the top of the screen: the dot stays under it.
    let clamped = screen.clamp(Vec2::new(36.0, 112.0), size - Vec2::splat(52.0));

    for (mut v, mut n) in &mut dot_q {
        v.set_if_neq(Visibility::Inherited);
        n.left = px(clamped.x - 44.0);
        n.top = px(clamped.y - 8.0);
    }
    let tag = if rising {
        format!("SUMMIT {:.0}m  |  +{:.0}m", dist, margin.max(0.0))
    } else {
        format!("SUMMIT {:.0}m", dist)
    };
    let col = if rising && margin < 22.0 { RED } else { AMBER };
    for (mut t, mut tc) in &mut label_q {
        t.set_if_neq(Text(tag.clone()));
        tc.set_if_neq(TextColor(col));
    }
}
