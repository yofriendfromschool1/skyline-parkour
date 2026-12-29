//! Stash bags: glowing satchels hidden where only good movement gets you.
//!
//! The city decides where they are; the profile remembers which are taken, so
//! every player has their own set in every city.

use crate::audio::{self, Sfx, Sounds};
use crate::city_view::{CityPart, CityRes};
use crate::fx::SparkAt;
use crate::life::Builder;
use crate::player::Player;
use crate::profile::Profile;
use crate::session::{NOTICE, Session};
use crate::settings::Settings;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use shared::city::{Rarity, Stash};
use shared::movement::Tuning;
use shared::progress::bag_xp;

/// How close the player's feet have to come.
const REACH: f32 = 1.35;
/// The HUD points at bags within this distance.
const HINT: f32 = 60.0;

#[derive(Component)]
pub struct Bag {
    index: usize,
    stash: Stash,
}

/// The closest bag still out there, for the HUD.
#[derive(Resource, Default)]
pub struct Nearest(pub Option<(Rarity, f32)>);

pub fn color(r: Rarity) -> LinearRgba {
    match r {
        Rarity::Common => LinearRgba::rgb(0.30, 1.0, 0.42),
        Rarity::Rare => LinearRgba::rgb(0.46, 0.20, 1.0),
        Rarity::Epic => LinearRgba::rgb(1.0, 0.55, 0.06),
    }
}

pub fn name(r: Rarity) -> &'static str {
    match r {
        Rarity::Common => "Common",
        Rarity::Rare => "Rare",
        Rarity::Epic => "Epic",
    }
}

/// Whether feet at `pos` can pick up a bag lying at `bag`.
pub fn in_reach(pos: Vec3, bag: Vec3) -> bool {
    let d = pos - bag;
    d.xz().length() < REACH && (-1.9..1.6).contains(&d.y)
}

/// Canvas satchel: body, flap, side pockets and strap.
fn canvas() -> Mesh {
    let mut b = Builder::default();
    let (dark, mid) = ([0.115, 0.120, 0.130], [0.230, 0.235, 0.245]);
    b.block(Vec3::ZERO, Vec3::new(0.27, 0.19, 0.11), dark);
    b.block(Vec3::new(0.0, 0.07, 0.115), Vec3::new(0.275, 0.13, 0.02), mid);
    b.block(Vec3::new(0.0, 0.195, 0.0), Vec3::new(0.275, 0.018, 0.13), mid);
    for x in [-0.30, 0.30] {
        b.block(Vec3::new(x, -0.04, 0.0), Vec3::new(0.035, 0.12, 0.08), mid);
        b.block(Vec3::new(x * 0.72, 0.31, 0.0), Vec3::new(0.018, 0.12, 0.035), dark);
    }
    b.block(Vec3::new(0.0, 0.43, 0.0), Vec3::new(0.235, 0.018, 0.035), dark);
    b.mesh()
}

/// Seams, buckle and tag, which glow in the bag's colour.
fn seams() -> Mesh {
    let mut b = Builder::default();
    let w = [1.0; 3];
    b.block(Vec3::new(0.0, -0.065, 0.137), Vec3::new(0.275, 0.009, 0.006), w);
    b.block(Vec3::new(0.0, -0.045, 0.142), Vec3::new(0.045, 0.036, 0.010), w);
    for x in [-0.274, 0.274] {
        b.block(Vec3::new(x, 0.0, 0.114), Vec3::new(0.007, 0.19, 0.007), w);
        b.block(Vec3::new(x, 0.0, -0.114), Vec3::new(0.007, 0.19, 0.007), w);
    }
    b.block(Vec3::new(0.0, -0.194, 0.0), Vec3::new(0.27, 0.007, 0.11), w);
    b.mesh()
}

/// Two crossed sheets of light that fade upward and to the sides.
fn beacon(height: f32) -> Mesh {
    let mut b = Builder::default();
    for side in [Vec3::X, Vec3::Z] {
        for k in 0..6 {
            let (y0, y1) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
            for (l, r) in [(-1.0f32, 0.0f32), (0.0, 1.0)] {
                let corner = |s: f32, y: f32| (side * s * 0.22 + Vec3::Y * y * height, (1.0 - s.abs()) * (1.0 - y).powi(2));
                b.sheet([corner(l, y0), corner(r, y0), corner(r, y1), corner(l, y1)]);
            }
        }
    }
    b.mesh()
}

/// Put out the bags this player has not found yet.
pub fn populate(
    mut commands: Commands,
    city: Res<CityRes>,
    profile: Res<Profile>,
    old: Query<Entity, With<Bag>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut last: Local<Option<(u64, shared::GameMode, bool)>>,
) {
    let want = (city.city.seed, city.city.mode, city.city.is_lava_map);
    if *last == Some(want) {
        return;
    }
    *last = Some(want);
    for e in &old {
        commands.entity(e).try_despawn();
    }
    let cloth = mats.add(StandardMaterial { perceptual_roughness: 0.85, ..default() });
    let (body, trim) = (meshes.add(canvas()), meshes.add(seams()));
    let looks = [Rarity::Common, Rarity::Rare, Rarity::Epic].map(|r| {
        let c = color(r);
        let height = [7.0, 13.0, 24.0][r as usize];
        (
            mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * 14.0, ..default() }),
            mats.add(StandardMaterial {
                base_color: Color::LinearRgba(c * 0.55),
                unlit: true,
                alpha_mode: AlphaMode::Add,
                cull_mode: None,
                fog_enabled: false,
                ..default()
            }),
            meshes.add(beacon(height)),
        )
    });
    for (index, stash) in city.city.stashes.iter().enumerate() {
        if profile.data.has_bag(city.city.seed, index) {
            continue;
        }
        let (glow, light, beam) = &looks[stash.rarity as usize];
        commands
            .spawn((CityPart, Bag { index, stash: *stash }, Transform::from_translation(stash.pos), Visibility::default()))
            .with_children(|p| {
                p.spawn((Mesh3d(body.clone()), MeshMaterial3d(cloth.clone()), Transform::from_xyz(0.0, 0.62, 0.0)));
                p.spawn((Mesh3d(trim.clone()), MeshMaterial3d(glow.clone()), Transform::from_xyz(0.0, 0.62, 0.0), NotShadowCaster));
                p.spawn((Mesh3d(beam.clone()), MeshMaterial3d(light.clone()), Transform::default(), NotShadowCaster));
            });
    }
}

/// Turn the bags, and hand over the one the player touches.
#[allow(clippy::too_many_arguments)]
pub fn collect(
    mut commands: Commands,
    player: Res<Player>,
    city: Res<CityRes>,
    settings: Res<Settings>,
    sounds: Res<Sounds>,
    mut profile: ResMut<Profile>,
    mut session: ResMut<Session>,
    mut nearest: ResMut<Nearest>,
    mut sparks: MessageWriter<SparkAt>,
    mut bags: Query<(Entity, &Bag, &mut Transform)>,
    time: Res<Time>,
) {
    let t = time.elapsed_secs();
    let seed = city.city.seed;
    let fair = player.bot.is_none() && player.tune == Tuning::default();
    let feet = player.sim.pos;
    let mut best: Option<(Rarity, f32)> = None;
    for (e, bag, mut tf) in &mut bags {
        let d = bag.stash.pos.distance(feet);
        if d < 260.0 {
            tf.rotation = Quat::from_rotation_y(t * 0.9 + bag.index as f32);
            tf.translation.y = bag.stash.pos.y + 0.07 * (t * 1.7 + bag.index as f32).sin();
        }
        if d < HINT && best.is_none_or(|b| d < b.1) {
            best = Some((bag.stash.rarity, d));
        }
        if !fair || !in_reach(feet, bag.stash.pos) {
            continue;
        }
        let r = bag.stash.rarity;
        let Some(news) = profile.data.collect(seed, bag.index, r) else { continue };
        let all = city.city.stashes.iter().enumerate().filter(|(_, s)| s.rarity == r);
        let (found, total) = all.fold((0, 0), |(f, n), (i, _)| (f + profile.data.has_bag(seed, i) as u32, n + 1));
        session.say(format!("{} stash bag, {found} of {total} in this city", name(r)), NOTICE);
        profile.credit(bag_xp(r), &format!("{} stash", name(r).to_lowercase()), news, &mut session);
        let c = color(r);
        sparks.write(SparkAt { pos: bag.stash.pos + Vec3::Y * 0.7, color: [c.red, c.green, c.blue] });
        audio::play(&mut commands, &sounds, Sfx::Bag, 0.9 * settings.audio.master * settings.audio.sfx, [0.9, 1.0, 1.19][r as usize]);
        commands.entity(e).despawn();
    }
    nearest.0 = best;
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::city::City;
    use shared::loadout::{Need, SKINS};

    #[test]
    fn bags_are_taken_by_touch_only() {
        let bag = Vec3::new(10.0, 40.0, -5.0);
        assert!(in_reach(bag, bag));
        assert!(in_reach(bag + Vec3::new(0.9, 0.3, 0.6), bag));
        assert!(!in_reach(bag + Vec3::new(1.4, 0.0, 0.4), bag));
        // Not through the floor from the storey below, or from high above.
        assert!(!in_reach(bag - Vec3::Y * 3.0, bag));
        assert!(!in_reach(bag + Vec3::Y * 2.5, bag));
    }

    #[test]
    fn one_city_holds_enough_bags_for_every_skin() {
        let city = City::generate(shared::DEFAULT_SEED);
        for s in &SKINS {
            if let Some(Need::Bags(r, n)) = s.needs {
                let there = city.stashes.iter().filter(|b| b.rarity == r).count() as u32;
                assert!(there >= n, "{} needs {n} {} bags, the city has {there}", s.name, name(r));
            }
        }
    }
}
