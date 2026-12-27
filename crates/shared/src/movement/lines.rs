//! The zipline pack: up to three cables of one's own, pole to pole.

use super::*;
use crate::protocol::MAX_LINES;

/// Height of a pole, and so of a cable above the floor it stands on.
pub const POLE: f32 = 2.7;

impl PlayerSim {
    /// Where the back key would put a pole: the floor being looked at, or underfoot.
    fn pole_spot(&self, world: &impl CollisionWorld, reach: f32) -> Option<Vec3> {
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        world.cast_ray(eye, look_dir(self.yaw, self.pitch), reach).filter(|h| h.normal.y > 0.9 && h.dist > 0.0).map(|h| h.point)
    }

    /// One of the player's own cables that the view rests on: near its ends or
    /// anywhere along it.
    fn faced_line(&self, tune: &Tuning) -> Option<usize> {
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let ahead = look_dir(self.yaw, self.pitch);
        let off = |z: &Zipline| {
            (0..=40).map(|k| z.a.lerp(z.b, k as f32 / 40.0)).chain([z.a - Vec3::Y * POLE * 0.5, z.b - Vec3::Y * POLE * 0.5]).map(|p| p - eye).filter(|to| to.length() < tune.line_throw).map(|to| to.angle_between(ahead)).fold(9.0, f32::min)
        };
        let best = self.lines.iter().map(off).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
        (best.1 < 0.16).then_some(best.0)
    }

    /// The back key: take back the cable being faced, or set a first pole.
    pub(super) fn set_pole(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.back_cd > 0.0 || self.path.is_some() {
            return;
        }
        self.wait_back(0.2);
        if self.line_start.is_none()
            && let Some(i) = self.faced_line(tune)
        {
            let line = self.lines.remove(i);
            self.events.push(MoveEvent::LineBack(line.a));
            return;
        }
        if self.lines.len() >= MAX_LINES {
            self.events.push(MoveEvent::Denied(Denied::Lines));
            return;
        }
        let under = || world.cast_ray(self.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 4.0).filter(|h| h.normal.y > 0.9).map(|h| h.point);
        match self.pole_spot(world, tune.line_throw).or_else(under) {
            // On the pole that is already waiting: take that one back.
            Some(at) if self.line_start.is_some_and(|s| s.distance(at) < 1.3) => {
                self.line_start = None;
                self.events.push(MoveEvent::LineBack(at));
            }
            Some(at) => {
                self.line_start = Some(at);
                self.events.push(MoveEvent::LinePole(at));
            }
            None => self.events.push(MoveEvent::GearDenied),
        }
    }

    /// Where the far end would go now: the top of a pole on a floor, or a wall itself.
    pub fn line_end(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<(Vec3, Vec3)> {
        let from = self.line_start? + Vec3::Y * POLE;
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let hit = world.cast_ray(eye, look_dir(self.yaw, self.pitch), tune.line_max).filter(|h| h.dist > 0.0 && h.normal.y > -0.5)?;
        let to = if hit.normal.y > 0.9 { hit.point + Vec3::Y * POLE } else { hit.point + hit.normal * 0.25 };
        let len = from.distance(to);
        let free = || {
            let dir = (to - from) / len;
            // Room for the cable, and for whoever hangs from it.
            world.cast_ray(from, dir, len - 0.3).is_none() && world.cast_ray(from + dir * 1.5 - Vec3::Y * 1.2, dir, (len - 4.0).max(0.1)).is_none()
        };
        ((6.0..=tune.line_max).contains(&len) && free()).then_some((from, to))
    }

    /// The arm key, with a first pole waiting.
    pub(super) fn finish_line(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        let Some((a, b)) = self.line_end(world, tune) else {
            self.events.push(MoveEvent::Denied(Denied::LineBlocked));
            return;
        };
        self.line_start = None;
        self.lines.push(Zipline { a, b });
        self.counts.back = self.counts.back.wrapping_add(1);
        self.events.push(MoveEvent::LineSet(a, b));
    }
}
