//! Avian as the movement controller's view of the world.

use avian3d::parry::query::contact;
use avian3d::prelude::*;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use shared::world::{Capsule, CollisionWorld, Hit, SKIN, resolve_penetrations};

/// [`CollisionWorld`] backed by Avian's collider trees, using the same shapecast
/// settings as the headless world so tests and game agree.
#[derive(SystemParam)]
pub struct AvianWorld<'w, 's> {
    query: SpatialQuery<'w, 's>,
    colliders: Query<'w, 's, (&'static Collider, &'static Position, &'static Rotation)>,
}

fn shape(cap: Capsule) -> Collider {
    Collider::capsule(cap.radius, cap.segment())
}

impl AvianWorld<'_, '_> {
    fn contacts(&self, cap: Capsule, feet: Vec3) -> Vec<(Vec3, f32)> {
        let body = shape(cap);
        let center = cap.center(feet);
        let pose = avian3d::parry::math::Pose::from_translation(center);
        let mut out = Vec::new();
        for e in self.query.aabb_intersections_with_aabb(body.aabb(center, Quat::IDENTITY, 0.0)) {
            let Ok((c, p, r)) = self.colliders.get(e) else { continue };
            let other = avian3d::parry::math::Pose::from_parts(p.0, r.0);
            if let Ok(Some(c)) = contact(&other, c.shape_scaled().as_ref(), &pose, body.shape_scaled().as_ref(), 0.0) {
                out.push((c.normal1, -c.dist));
            }
        }
        out
    }
}

impl CollisionWorld for AvianWorld<'_, '_> {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let d = Dir3::new(dir).ok()?;
        let h = self.query.cast_ray(origin, d, max, true, &SpatialQueryFilter::default())?;
        Some(Hit { dist: h.distance, normal: h.normal, point: origin + dir * h.distance })
    }

    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let d = Dir3::new(dir).ok()?;
        let config = ShapeCastConfig {
            max_distance: max,
            target_distance: SKIN,
            compute_contact_on_penetration: true,
            ignore_origin_penetration: true,
        };
        let h = self.query.cast_shape(&shape(cap), cap.center(feet), Quat::IDENTITY, d, &config, &SpatialQueryFilter::default())?;
        Some(Hit { dist: h.distance, normal: h.normal1, point: h.point1 })
    }

    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool {
        self.contacts(cap, feet).iter().any(|c| c.1 > 1e-3)
    }

    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3 {
        resolve_penetrations(&self.contacts(cap, feet))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city_view::CityPart;
    use shared::SIM_DT;
    use shared::bot::Bot;
    use shared::city::City;
    use shared::movement::{MoveInput, PlayerSim, STAND, Tuning, yaw_of};
    use shared::world::{BoxWorld, Shape};

    #[derive(Resource)]
    struct Fixture(City, BoxWorld);

    /// What the check found; it runs on a worker thread, so it reports here.
    #[derive(Resource, Default)]
    struct Done(Vec<String>);

    fn app(system: fn(AvianWorld, Res<Fixture>, ResMut<Done>)) -> Vec<String> {
        let city = City::generate(shared::DEFAULT_SEED);
        let world = city.world();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), bevy::mesh::MeshPlugin, PhysicsPlugins::default()));
        app.world_mut().spawn_batch(
            city.solids
                .iter()
                .filter(|s| s.collides())
                .map(|s| {
                    let shape = match s.shape {
                        Shape::Box => Collider::cuboid(s.half.x * 2.0, s.half.y * 2.0, s.half.z * 2.0),
                        Shape::Cylinder => Collider::cylinder(s.half.x, s.half.y * 2.0),
                    };
                    (CityPart, RigidBody::Static, shape, Transform::from_translation(s.center).with_rotation(s.rot))
                })
                .collect::<Vec<_>>(),
        );
        app.insert_resource(Fixture(city, world)).init_resource::<Done>();
        app.finish();
        app.cleanup();
        for _ in 0..4 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        app.add_systems(Update, system);
        app.update();
        let report = std::mem::take(&mut app.world_mut().resource_mut::<Done>().0);
        println!("{}", report.join("\n"));
        report
    }

    #[test]
    fn avian_and_headless_world_answer_alike() {
        let report = app(|avian, f, mut done| {
            let mut rng = shared::rng::Rng::new(4);
            let mut hits = 0;
            for _ in 0..4000 {
                let b = &f.0.buildings[rng.below(f.0.buildings.len())];
                let p = Vec3::new(rng.range(b.min.x - 6.0, b.max.x + 6.0), b.roof + rng.range(-3.0, 5.0), rng.range(b.min.y - 6.0, b.max.y + 6.0));
                if f.1.overlaps(STAND, p) {
                    continue;
                }
                let dir = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)).normalize();
                let (x, y) = (avian.cast_capsule(STAND, p, dir, 8.0), f.1.cast_capsule(STAND, p, dir, 8.0));
                assert_eq!(x.is_some(), y.is_some(), "sweep from {p} along {dir}: {x:?} vs {y:?}");
                if let (Some(x), Some(y)) = (x, y) {
                    hits += 1;
                    assert!((x.dist - y.dist).abs() < 0.02, "{} vs {}", x.dist, y.dist);
                }
                let (x, y) = (avian.cast_ray(p, dir, 20.0), f.1.cast_ray(p, dir, 20.0));
                assert_eq!(x.map(|h| (h.dist * 100.0).round()), y.map(|h| (h.dist * 100.0).round()));
            }
            done.0.push(format!("{hits} sweeps hit something"));
            assert!(hits > 500, "only {hits} hits: the comparison proves nothing");
        });
        assert_eq!(report.len(), 1, "check did not run");
    }

    #[test]
    fn every_course_can_be_run_on_avian() {
        let report = app(|avian, f, mut done| {
            for course in f.0.courses.iter().filter(|c| c.gates.len() < 30) {
                let start = course.path[0].pos;
                let mut p = PlayerSim::new(start + Vec3::Y * 0.05, yaw_of(course.path[1].pos - start));
                course.kit.wear(&mut p.loadout);
                let mut bot = Bot::new(course.path.clone(), start);
                for _ in 0..12 {
                    p.step(&MoveInput { yaw: p.yaw, ..default() }, &avian, &f.0.features, &Tuning::default(), SIM_DT);
                }
                let mut t = 0.0;
                while !bot.done() && bot.leg_t < 26.0 {
                    let i = bot.think(&p, &avian, SIM_DT);
                    p.step(&i, &avian, &f.0.features, &Tuning::default(), SIM_DT);
                    p.events.clear();
                    t += SIM_DT;
                }
                let end = if bot.done() { "finished".to_string() } else { format!("STUCK on leg {} at {:.1} in {:?}", bot.next, p.pos, p.state) };
                done.0.push(format!("{}: {end} after {t:.1} s on Avian", course.name));
            }
        });
        assert_eq!(report.len(), 14, "not every course was run");
        assert!(report.iter().all(|r| r.contains("finished")), "{}", report.join("\n"));
    }
}
