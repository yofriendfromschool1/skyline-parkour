//! Surface weather immersion: bounded pool of left/right alternating shoe footprints
//! (snow impressions & trailing damp shoeprints) plus 3D rain/puddle splash droplet bursts
//! and expanding concentric puddle ripple rings.
//!
//! Zero-leak guarantee: every entity, mesh, texture, and quantized-alpha material is
//! allocated ONCE at startup in fixed-size ring buffers and reused in place forever.

use crate::city_view::CityRes;
use crate::player::Player;
use crate::room::Room;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use shared::climate::{FOOTPRINT_CAP, FootprintKind, FootprintPool, puddle_depth};
use shared::movement::{MoveEvent, MoveState, Trick};
use shared::rng::Rng;
use shared::world::CollisionWorld;
use std::f32::consts::TAU;

const ALPHA_BUCKETS: usize = 8;
const DROPLET_CAP: usize = 96;
const RIPPLE_CAP: usize = 32;

#[derive(Component)]
pub struct FootprintDecal;

#[derive(Component)]
pub struct SplashDroplet {
    vel: Vec3,
    life: f32,
    max: f32,
    size: f32,
}

#[derive(Component)]
pub struct PuddleRipple {
    life: f32,
    max: f32,
    max_radius: f32,
}

#[derive(Resource)]
pub struct WeatherFx {
    pub pool: FootprintPool,
    snow_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS],
    wet_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS],
    ripple_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS],
    left_shoe: Handle<Mesh>,
    right_shoe: Handle<Mesh>,
    prints: Vec<Entity>,
    droplets: Vec<Entity>,
    ripples: Vec<Entity>,
    drop_cursor: usize,
    ripple_cursor: usize,
    slide_timer: f32,
    rng: Rng,
}

/// Build a horizontal textured quad lying flat on XZ, optionally mirrored on U for the right shoe.
fn flat_quad(width: f32, length: f32, mirror_u: bool) -> Mesh {
    let (hw, hl) = (width * 0.5, length * 0.5);
    let (u0, u1) = if mirror_u { (1.0, 0.0) } else { (0.0, 1.0) };
    // Forward is -Z (toe toward -Z, heel toward +Z).
    let pos = vec![[-hw, 0.0, -hl], [hw, 0.0, -hl], [hw, 0.0, hl], [-hw, 0.0, hl]];
    let nor = vec![[0.0, 1.0, 0.0]; 4];
    let uv = vec![[u0, 0.0], [u1, 0.0], [u1, 1.0], [u0, 1.0]];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]))
}

/// Procedural athletic parkour shoe outsole texture (left shoe; mirrored for right).
/// White RGB + crisp alpha silhouette with forefoot, tapered arch, heel pad, and herringbone tread.
pub fn shoe_sole_image() -> Image {
    let (w, h) = (64usize, 128usize);
    let mut data = vec![0u8; w * h * 4];
    for py in 0..h {
        // v = 0 at toe, v = 1 at heel
        let v = (py as f32 + 0.5) / h as f32;
        for px in 0..w {
            let u = (px as f32 + 0.5) / w as f32;
            // Subtle anatomical curve of a left shoe (inward arch on +u side).
            let cx = 0.50 + 0.045 * ((v - 0.35) * 4.2).sin() - 0.03 * (1.0 - v);
            let half_w = if v < 0.08 {
                0.0
            } else if v < 0.44 {
                // Rounded forefoot / ball
                let t = ((v - 0.08) / 0.36).clamp(0.0, 1.0);
                0.34 * (t * std::f32::consts::FRAC_PI_2).sin().powf(0.55)
            } else if v < 0.68 {
                // Tapered arch
                let t = (v - 0.44) / 0.24;
                0.33 - 0.11 * (t * std::f32::consts::PI).sin()
            } else if v < 0.94 {
                // Rounded heel pad
                let t = ((v - 0.68) / 0.26).clamp(0.0, 1.0);
                0.28 * (1.0 - t * t * 0.92).max(0.0).sqrt()
            } else {
                0.0
            };

            let dx = (u - cx).abs();
            // Deeper arch indentation on the medial side (+u for left shoe).
            let arch_cut = if u > cx && (0.42..0.72).contains(&v) {
                0.065 * (((v - 0.42) / 0.30) * std::f32::consts::PI).sin()
            } else {
                0.0
            };
            let eff_w = (half_w - arch_cut).max(0.0);
            let edge = ((eff_w - dx) / 0.045).clamp(0.0, 1.0);
            let rim = edge * edge * (3.0 - 2.0 * edge);

            // Tread lugs: herringbone bars in forefoot & heel, recessed gap in midfoot arch.
            let chevron = ((v * 26.0 + dx * 6.5).sin() * 0.5 + 0.5).powf(0.7);
            let arch_hollow = if (0.50..0.66).contains(&v) { 0.42 } else { 1.0 };
            let perimeter = if eff_w > 0.05 && (eff_w - dx) < 0.055 { 1.0 } else { 0.0 };
            let tread = (0.38 + 0.62 * chevron).max(perimeter) * arch_hollow;

            let alpha = (rim * tread).clamp(0.0, 1.0);
            // Slight interior shading so deep snow lug grooves read crisply.
            let shade = (0.72 + 0.28 * tread).clamp(0.0, 1.0);
            let s = (shade * 255.0) as u8;
            let a = (alpha * 255.0) as u8;
            let idx = (py * w + px) * 4;
            data[idx] = s;
            data[idx + 1] = s;
            data[idx + 2] = s;
            data[idx + 3] = a;
        }
    }
    let mut img = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// Procedural expanding concentric water ripple ring texture.
pub fn ripple_ring_image() -> Image {
    let n = 64usize;
    let mut data = vec![0u8; n * n * 4];
    for py in 0..n {
        let y = (py as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        for px in 0..n {
            let x = (px as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let r = x.hypot(y);
            // Primary outer crest + softer inner secondary crest.
            let ring1 = (-((r - 0.80) / 0.075).powi(2)).exp();
            let ring2 = (-((r - 0.54) / 0.065).powi(2)).exp() * 0.55;
            let a = ((ring1 + ring2) * (1.0 - ((r - 0.92) / 0.08).clamp(0.0, 1.0))).clamp(0.0, 1.0);
            let idx = (py * n + px) * 4;
            data[idx] = 225;
            data[idx + 1] = 242;
            data[idx + 2] = 255;
            data[idx + 3] = (a * 255.0) as u8;
        }
    }
    let mut img = Image::new(
        Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

fn bucket(alpha: f32) -> usize {
    ((alpha.clamp(0.0, 1.0) * (ALPHA_BUCKETS as f32 - 0.001)) as usize).min(ALPHA_BUCKETS - 1)
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let sole_tex = images.add(shoe_sole_image());
    let ripple_tex = images.add(ripple_ring_image());

    let snow_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS] = std::array::from_fn(|i| {
        let a = (i as f32 + 1.0) / ALPHA_BUCKETS as f32;
        mats.add(StandardMaterial {
            // Packed cool-blue shadow impression pressed into white snow.
            base_color: Color::srgba(0.28, 0.36, 0.48, 0.72 * a),
            base_color_texture: Some(sole_tex.clone()),
            perceptual_roughness: 0.92,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })
    });
    let wet_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS] = std::array::from_fn(|i| {
        let a = (i as f32 + 1.0) / ALPHA_BUCKETS as f32;
        mats.add(StandardMaterial {
            // Dark glossy damp shoeprint after stepping out of puddles.
            base_color: Color::srgba(0.06, 0.08, 0.11, 0.56 * a),
            base_color_texture: Some(sole_tex.clone()),
            perceptual_roughness: 0.14,
            reflectance: 0.75,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })
    });
    let ripple_mats: [Handle<StandardMaterial>; ALPHA_BUCKETS] = std::array::from_fn(|i| {
        let a = (i as f32 + 1.0) / ALPHA_BUCKETS as f32;
        mats.add(StandardMaterial {
            base_color: Color::srgba(0.78, 0.90, 1.0, 0.68 * a),
            base_color_texture: Some(ripple_tex.clone()),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })
    });

    let droplet_mat = mats.add(StandardMaterial {
        base_color: Color::srgba(0.76, 0.88, 0.98, 0.72),
        emissive: LinearRgba::rgb(0.18, 0.28, 0.38),
        perceptual_roughness: 0.06,
        reflectance: 0.95,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    let left_shoe = meshes.add(flat_quad(0.17, 0.34, false));
    let right_shoe = meshes.add(flat_quad(0.17, 0.34, true));
    let ripple_mesh = meshes.add(flat_quad(1.0, 1.0, false));
    let droplet_mesh = meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap());

    let prints: Vec<Entity> = (0..FOOTPRINT_CAP)
        .map(|_| {
            commands
                .spawn((
                    FootprintDecal,
                    Mesh3d(left_shoe.clone()),
                    MeshMaterial3d(snow_mats[ALPHA_BUCKETS - 1].clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                    crate::rays::NotForRays,
                ))
                .id()
        })
        .collect();

    let droplets: Vec<Entity> = (0..DROPLET_CAP)
        .map(|_| {
            commands
                .spawn((
                    SplashDroplet { vel: Vec3::ZERO, life: 0.0, max: 0.4, size: 0.03 },
                    Mesh3d(droplet_mesh.clone()),
                    MeshMaterial3d(droplet_mat.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                    crate::rays::NotForRays,
                ))
                .id()
        })
        .collect();

    let ripples: Vec<Entity> = (0..RIPPLE_CAP)
        .map(|_| {
            commands
                .spawn((
                    PuddleRipple { life: 0.0, max: 0.55, max_radius: 1.0 },
                    Mesh3d(ripple_mesh.clone()),
                    MeshMaterial3d(ripple_mats[ALPHA_BUCKETS - 1].clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                    crate::rays::NotForRays,
                ))
                .id()
        })
        .collect();

    commands.insert_resource(WeatherFx {
        pool: FootprintPool::new(),
        snow_mats,
        wet_mats,
        ripple_mats,
        left_shoe,
        right_shoe,
        prints,
        droplets,
        ripples,
        drop_cursor: 0,
        ripple_cursor: 0,
        slide_timer: 0.0,
        rng: Rng::new(0xF007_D3C4),
    });
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    player: Res<Player>,
    city: Res<CityRes>,
    room: Res<Room>,
    time: Res<Time>,
    mut fx: ResMut<WeatherFx>,
    mut print_q: Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>, &mut Transform, &mut Visibility), (With<FootprintDecal>, Without<SplashDroplet>, Without<PuddleRipple>)>,
    mut drop_q: Query<(&mut SplashDroplet, &mut Transform, &mut Visibility), (Without<FootprintDecal>, Without<PuddleRipple>)>,
    mut rip_q: Query<(&mut PuddleRipple, &mut MeshMaterial3d<StandardMaterial>, &mut Transform, &mut Visibility), (Without<FootprintDecal>, Without<SplashDroplet>)>,
) {
    let dt = time.delta_secs().min(0.05);
    let fx = &mut *fx;
    let p = &player.sim;
    let outdoors = city.city.house_at(p.pos).is_none();
    let wetness = room.air.wet.max(room.air.rain);
    let in_rain = outdoors && wetness > 0.10;
    let puddle = if in_rain { puddle_depth(Vec2::new(p.pos.x, p.pos.z), wetness) } else { 0.0 };

    // Travel heading for shoe orientation (falls back to facing yaw when slow).
    let flat_v = Vec2::new(p.vel.x, p.vel.z);
    let travel_yaw = if flat_v.length_squared() > 0.25 { f32::atan2(-flat_v.x, -flat_v.y) } else { p.yaw };

    let mut spawn_splash = |origin: Vec3, count: usize, spread: f32, lift: f32, ripple_radius: f32| {
        // Spawn 3D water droplet burst from bounded ring buffer.
        for _ in 0..count {
            let e = fx.droplets[fx.drop_cursor];
            fx.drop_cursor = (fx.drop_cursor + 1) % DROPLET_CAP;
            if let Ok((mut d, mut tf, mut vis)) = drop_q.get_mut(e) {
                let ang = fx.rng.f() * TAU;
                let spd = fx.rng.range(0.35, 1.0) * spread;
                let life = fx.rng.range(0.24, 0.50);
                d.vel = Vec3::new(ang.cos() * spd, fx.rng.range(0.55, 1.25) * lift, ang.sin() * spd) + p.vel * 0.16;
                d.life = life;
                d.max = life;
                d.size = fx.rng.range(0.022, 0.048);
                tf.translation = origin + Vec3::Y * 0.04;
                tf.scale = Vec3::splat(d.size);
                vis.set_if_neq(Visibility::Inherited);
            }
        }
        // Spawn expanding concentric puddle ripple ring from bounded ring buffer.
        let re = fx.ripples[fx.ripple_cursor];
        fx.ripple_cursor = (fx.ripple_cursor + 1) % RIPPLE_CAP;
        if let Ok((mut r, mut mat, mut tf, mut vis)) = rip_q.get_mut(re) {
            r.life = 0.55;
            r.max = 0.55;
            r.max_radius = ripple_radius;
            mat.0 = fx.ripple_mats[ALPHA_BUCKETS - 1].clone();
            tf.translation = origin + Vec3::Y * 0.018;
            tf.rotation = Quat::IDENTITY;
            tf.scale = Vec3::new(0.14, 1.0, 0.14);
            vis.set_if_neq(Visibility::Inherited);
        }
    };

    // React to steps, landings, rolls, and slides.
    let ground_hit = |at: Vec3| -> Option<(Vec3, Vec3)> {
        let h = city.world.cast_ray(at + Vec3::Y * 0.45, Vec3::NEG_Y, 1.2)?;
        (h.normal.y > 0.72).then_some((at + Vec3::Y * (0.45 - h.dist), h.normal))
    };

    for e in &player.events {
        match e {
            MoveEvent::Step if p.grounded => {
                if let Some((slot, fp)) = fx.pool.stamp_step(p.pos, travel_yaw, room.air, outdoors)
                    && let Some((pos, normal)) = ground_hit(fp.pos)
                    && let Ok((mut mesh, mut mat, mut tf, mut vis)) = print_q.get_mut(fx.prints[slot])
                {
                    mesh.0 = if fp.right_foot { fx.right_shoe.clone() } else { fx.left_shoe.clone() };
                    mat.0 = match fp.kind {
                        FootprintKind::Snow => fx.snow_mats[ALPHA_BUCKETS - 1].clone(),
                        FootprintKind::Wet => fx.wet_mats[ALPHA_BUCKETS - 1].clone(),
                    };
                    let align = Quat::from_rotation_arc(Vec3::Y, normal.normalize_or(Vec3::Y));
                    tf.translation = pos + normal * 0.014;
                    tf.rotation = align * Quat::from_rotation_y(fp.yaw);
                    tf.scale = Vec3::ONE;
                    vis.set_if_neq(Visibility::Inherited);
                }
                if in_rain && let Some((pos, _)) = ground_hit(p.pos) {
                    let deep = puddle > 0.20;
                    let spd = p.speed();
                    let drops = if deep { 11 + (spd * 0.3) as usize } else { 5 };
                    spawn_splash(pos, drops.min(18), if deep { 2.6 + spd * 0.08 } else { 1.4 }, if deep { 2.3 } else { 1.2 }, if deep { 1.05 } else { 0.62 });
                }
            }
            MoveEvent::Land { impact } if in_rain => {
                if let Some((pos, _)) = ground_hit(p.pos) {
                    let mult = (*impact / 8.0).clamp(0.7, 2.2);
                    spawn_splash(pos, (14.0 * mult) as usize, 3.2 * mult, 2.8 * mult, (1.15 * mult).min(2.0));
                }
            }
            MoveEvent::HardLanding { .. } | MoveEvent::Trick(Trick::Roll) if in_rain => {
                if let Some((pos, _)) = ground_hit(p.pos) {
                    spawn_splash(pos, 24, 4.4, 3.2, 1.85);
                }
            }
            MoveEvent::Trick(Trick::Slide) if in_rain => {
                if let Some((pos, _)) = ground_hit(p.pos) {
                    spawn_splash(pos, 14, 3.4, 2.2, 1.35);
                }
            }
            _ => {}
        }
    }

    // Continuous water spray & ripples while sliding across wet roofs/streets.
    if in_rain && p.grounded && p.state == MoveState::Slide && p.speed() > 4.0 {
        fx.slide_timer -= dt;
        if fx.slide_timer <= 0.0 {
            fx.slide_timer = 0.075;
            if let Some((pos, _)) = ground_hit(p.pos) {
                spawn_splash(pos, 6, 2.8, 1.9, 0.90);
            }
        }
    } else {
        fx.slide_timer = 0.0;
    }

    // Advance footprint lifetimes & quantized fade materials cleanly (zero allocations).
    fx.pool.tick(dt);
    for (slot, maybe) in fx.pool.slots().iter().enumerate() {
        let Ok((_, mut mat, _, mut vis)) = print_q.get_mut(fx.prints[slot]) else { continue };
        match maybe {
            Some(fp) => {
                let b = bucket(fp.opacity());
                let want = match fp.kind {
                    FootprintKind::Snow => &fx.snow_mats[b],
                    FootprintKind::Wet => &fx.wet_mats[b],
                };
                if mat.0 != *want {
                    mat.0 = want.clone();
                }
            }
            None => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }

    // Advance pooled 3D water droplets.
    for (mut d, mut tf, mut vis) in &mut drop_q {
        if d.life <= 0.0 {
            continue;
        }
        d.life -= dt;
        if d.life <= 0.0 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        d.vel.y -= 13.5 * dt;
        tf.translation += d.vel * dt;
        let k = (d.life / d.max).clamp(0.0, 1.0);
        let dir = d.vel.normalize_or(Vec3::Y);
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
        let stretch = (1.0 + d.vel.length() * 0.22).min(3.0);
        tf.scale = Vec3::new(d.size * k, d.size * stretch * k, d.size * k);
    }

    // Advance pooled expanding puddle ripple rings.
    for (mut r, mut mat, mut tf, mut vis) in &mut rip_q {
        if r.life <= 0.0 {
            continue;
        }
        r.life -= dt;
        if r.life <= 0.0 {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let u = 1.0 - (r.life / r.max).clamp(0.0, 1.0);
        let radius = 0.14 + (r.max_radius - 0.14) * u.sqrt();
        tf.scale = Vec3::new(radius, 1.0, radius);
        let want = &fx.ripple_mats[bucket((1.0 - u).powf(1.3))];
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_shoe_sole_and_ripple_textures_have_crisp_alpha_profiles() {
        let sole = shoe_sole_image();
        let bytes = sole.data.as_ref().expect("sole bytes");
        let opaque = bytes.as_chunks::<4>().0.iter().filter(|p| p[3] > 128).count();
        let transparent = bytes.as_chunks::<4>().0.iter().filter(|p| p[3] < 8).count();
        assert!(opaque > 1200 && transparent > 2000, "sole silhouette opaque={opaque} transparent={transparent}");

        let rip = ripple_ring_image();
        let rbytes = rip.data.as_ref().expect("ripple bytes");
        let center_a = rbytes[(32 * 64 + 32) * 4 + 3];
        let ring_a = rbytes[(32 * 64 + 57) * 4 + 3];
        assert!(center_a < 20 && ring_a > 140, "ripple center={center_a} ring={ring_a}");
    }
}
