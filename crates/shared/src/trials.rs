//! Time-trial timing, used identically by the client (live splits) and the
//! server (checking claimed results).

use crate::movement::MoveState;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// How close to a ring's centre counts as passing it.
pub const GATE_RADIUS: f32 = 3.2;
/// Ring centre above the surface it stands on.
pub const GATE_LIFT: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrialEvent {
    Started,
    /// Index of the ring just passed, and the time.
    Split(usize, f32),
    Finished(f32),
}

/// Did the segment `a..b` come within reach of a gate?
pub fn passed(a: Vec3, b: Vec3, gate: Vec3) -> bool {
    let c = gate + Vec3::Y * (GATE_LIFT - 0.9);
    let d = b - a;
    let t = if d.length_squared() > 0.0 { ((c - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    c.distance(a + d * t) < GATE_RADIUS
}

#[derive(Clone, Debug, Default)]
pub struct Run {
    /// Next ring to pass; 0 means waiting at the start.
    pub next: usize,
    pub time: f32,
    pub splits: Vec<f32>,
}

impl Run {
    pub fn active(&self) -> bool {
        self.next > 0
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The player was moved without running. Back to the last ring is the price
    /// of a fall and the clock keeps going; anywhere else ends the run.
    pub fn warped(&mut self, gates: &[Vec3], to: Vec3, dt: f32) {
        if self.next > 0 && to.distance(gates[self.next - 1]) < 4.0 {
            self.time += dt;
        } else {
            self.reset();
        }
    }

    /// Advance by `dt` while the player moved from `a` to `b`.
    pub fn update(&mut self, gates: &[Vec3], a: Vec3, b: Vec3, dt: f32) -> Option<TrialEvent> {
        if self.next == 0 || (self.next == 1 && passed(a, b, gates[0])) {
            // The clock starts when leaving the start ring, so lining up inside
            // it costs nothing.
            let was = self.next;
            if passed(a, b, gates[0]) {
                self.next = 1;
                self.time = 0.0;
                self.splits.clear();
                return (was == 0).then_some(TrialEvent::Started);
            }
            return None;
        }
        self.time += dt;
        if passed(a, b, gates[self.next]) {
            self.splits.push(self.time);
            let i = self.next;
            self.next += 1;
            if self.next == gates.len() {
                self.next = 0;
                return Some(TrialEvent::Finished(self.time));
            }
            return Some(TrialEvent::Split(i, self.time));
        }
        None
    }
}

/// One sample of a recorded run.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct GhostSample {
    pub t: f32,
    pub pos: Vec3,
    pub yaw: f32,
    pub state: MoveState,
}

/// Best run of one course: saved locally and replayed as the ghost.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub ms: u32,
    pub splits: Vec<f32>,
    pub ghost: Vec<GhostSample>,
}

pub const GHOST_STEP: f32 = 0.05;

impl Record {
    pub fn ghost_at(&self, t: f32) -> Option<(GhostSample, Vec3)> {
        let i = self.ghost.partition_point(|s| s.t <= t);
        let a = *self.ghost.get(i.checked_sub(1)?)?;
        let b = *self.ghost.get(i)?;
        let k = (t - a.t) / (b.t - a.t).max(1e-4);
        let vel = (b.pos - a.pos) / (b.t - a.t).max(1e-4);
        Some((GhostSample { t, pos: a.pos.lerp(b.pos, k), yaw: crate::interp::lerp_angle(a.yaw, b.yaw, k), state: a.state }, vel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gates() -> Vec<Vec3> {
        vec![Vec3::ZERO, Vec3::new(0.0, 0.0, -30.0), Vec3::new(0.0, 0.0, -60.0)]
    }

    fn run(speed: f32, dt: f32) -> (Vec<TrialEvent>, Run) {
        let (mut r, mut ev, mut z) = (Run::default(), vec![], 8.0);
        while z > -70.0 {
            let n = z - speed * dt;
            ev.extend(r.update(&gates(), Vec3::new(0.0, 0.0, z), Vec3::new(0.0, 0.0, n), dt));
            z = n;
        }
        (ev, r)
    }

    #[test]
    fn times_do_not_depend_on_tick_rate() {
        for dt in [1.0 / 120.0, 1.0 / 30.0] {
            let (ev, _) = run(10.0, dt);
            assert_eq!(ev.len(), 3, "{ev:?}");
            assert_eq!(ev[0], TrialEvent::Started);
            let TrialEvent::Finished(t) = ev[2] else { panic!("{ev:?}") };
            // From leaving ring 0 to touching ring 2.
            assert!((t - (60.0 - 2.0 * (GATE_RADIUS - 0.06)) / 10.0).abs() < 0.08, "{t}");
        }
    }

    #[test]
    fn fast_players_cannot_tunnel_through_rings() {
        let (ev, _) = run(300.0, 1.0 / 30.0);
        assert!(matches!(ev.last(), Some(TrialEvent::Finished(_))));
    }

    #[test]
    fn falling_costs_time_but_teleporting_ends_the_run() {
        let g = gates();
        let mut r = Run { next: 2, time: 5.0, splits: vec![5.0] };
        r.warped(&g, g[1] + Vec3::Y * 0.05, 1.1);
        assert!(r.active() && (r.time - 6.1).abs() < 1e-5);
        r.warped(&g, g[2], 0.1);
        assert!(!r.active(), "skipping ahead must not keep the run");
    }

    #[test]
    fn skipping_a_ring_does_not_count() {
        let mut r = Run::default();
        let g = gates();
        r.update(&g, Vec3::ZERO, Vec3::ZERO, 0.01);
        assert!(r.active());
        let far = Vec3::new(50.0, 0.0, -60.0);
        assert_eq!(r.update(&g, Vec3::new(50.0, 0.0, 0.0), far, 1.0), None);
        assert_eq!(r.update(&g, far, g[2], 1.0), None, "finish must not trigger before ring 1");
    }
}
