//! Smooth playback of remote players from irregular snapshots.
//!
//! Each remote player gets a small jitter buffer on *their* clock. A playhead
//! follows a little behind the newest sample and speeds up or slows down by a few
//! percent to stay there, so uneven arrival never shows up as uneven motion.

use crate::protocol::PlayerState;
use std::collections::VecDeque;

/// Longest guess past the newest sample before holding still.
const MAX_EXTRAPOLATE: f64 = 0.22;

#[derive(Clone, Debug, Default)]
pub struct Track {
    samples: VecDeque<(f64, PlayerState)>,
    play: f64,
    /// Smoothed distance between where the playhead is and should be.
    error: f64,
    /// Smoothed unevenness of arrivals, seconds.
    jitter: f64,
    /// Smoothed spacing of samples, seconds.
    spacing: f64,
    last_arrival: f64,
}

impl Track {
    /// Add a sample stamped `t` (sender seconds) that arrived at `now` (local seconds).
    pub fn push(&mut self, t: f64, now: f64, s: PlayerState) {
        if let Some((last, prev)) = self.samples.back().copied() {
            if t <= last {
                return;
            }
            if prev.warp != s.warp || t - last > 2.0 {
                self.samples.clear();
                self.play = t - self.delay();
                self.error = 0.0;
            } else {
                let gap = t - last;
                let uneven = ((now - self.last_arrival) - gap).abs();
                self.jitter += (uneven.min(0.3) - self.jitter) * 0.08;
                self.spacing += (gap.min(0.2) - self.spacing) * 0.08;
            }
        } else {
            self.spacing = 0.03;
            self.jitter = 0.01;
            self.play = t - self.delay();
        }
        self.last_arrival = now;
        self.samples.push_back((t, s));
        while self.samples.len() > 64 {
            self.samples.pop_front();
        }
        let e = t - self.delay() - self.play;
        self.error += (e - self.error) * 0.12;
        if self.error.abs() > 0.6 {
            self.play += self.error;
            self.error = 0.0;
        }
    }

    /// How far behind the newest sample playback runs.
    pub fn delay(&self) -> f64 {
        (self.spacing * 1.6 + self.jitter * 2.5 + 0.012).clamp(0.04, 0.25)
    }

    /// Move the playhead by one frame and return what to draw.
    pub fn advance(&mut self, dt: f64) -> Option<PlayerState> {
        let rate = 1.0 + (self.error * 1.5).clamp(-0.08, 0.08);
        self.play += dt * rate;
        self.error -= dt * (rate - 1.0);
        while self.samples.len() > 2 && self.samples[1].0 <= self.play {
            self.samples.pop_front();
        }
        self.sample()
    }

    fn sample(&self) -> Option<PlayerState> {
        let (t0, a) = *self.samples.front()?;
        let Some(&(t1, b)) = self.samples.get(1) else {
            return Some(extrapolate(a, self.play - t0));
        };
        if self.play >= t1 {
            return Some(extrapolate(b, self.play - t1));
        }
        let span = (t1 - t0).max(1e-4);
        let k = ((self.play - t0) / span).clamp(0.0, 1.0) as f32;
        let h = span as f32;
        // Cubic Hermite: positions and velocities both line up at the samples.
        let (k2, k3) = (k * k, k * k * k);
        let pos = a.pos * (2.0 * k3 - 3.0 * k2 + 1.0)
            + a.vel * (h * (k3 - 2.0 * k2 + k))
            + b.pos * (3.0 * k2 - 2.0 * k3)
            + b.vel * (h * (k3 - k2));
        // Sharp events (landings, kicks) make the velocities disagree with the
        // displacement; fall back to a straight line there.
        let straight = a.pos.lerp(b.pos, k);
        let pos = if pos.distance(straight) > 0.35 { straight } else { pos };
        let near = if k < 0.5 { a } else { b };
        Some(PlayerState {
            pos,
            vel: a.vel.lerp(b.vel, k),
            yaw: lerp_angle(a.yaw, b.yaw, k),
            pitch: a.pitch + (b.pitch - a.pitch) * k,
            ..near
        })
    }
}

fn extrapolate(s: PlayerState, dt: f64) -> PlayerState {
    let t = dt.clamp(0.0, MAX_EXTRAPOLATE) as f32;
    // Ease out so a stalled connection glides to a stop.
    let reach = t - t * t / (2.0 * MAX_EXTRAPOLATE as f32) * 0.5;
    PlayerState { pos: s.pos + s.vel * reach, ..s }
}

pub fn lerp_angle(a: f32, b: f32, k: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    a + ((b - a + PI).rem_euclid(TAU) - PI) * k
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// A runner on a curved path, sampled at 60 Hz, delivered with latency,
    /// jitter and loss. Returns (worst step error, worst path error, delay).
    fn simulate(latency: f64, jitter: f64, loss: f32) -> (f32, f32, f64) {
        let truth = |t: f64| {
            let a = t * 0.8;
            PlayerState {
                pos: Vec3::new((a.sin() * 14.0) as f32, (t * 2.0).sin().abs() as f32, (-10.0 * t) as f32),
                vel: Vec3::new(
                    (a.cos() * 14.0 * 0.8) as f32,
                    ((t * 2.0).cos() * 2.0 * (t * 2.0).sin().signum()) as f32,
                    -10.0,
                ),
                ..Default::default()
            }
        };
        let mut rng = crate::rng::Rng::new(11);
        let mut inbox: Vec<(f64, f64)> = (0..1200)
            .filter_map(|i| {
                let t = i as f64 / 60.0;
                (!rng.chance(loss)).then(|| (t + latency + jitter * rng.f() as f64, t))
            })
            .collect();
        inbox.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut track = Track::default();
        let (mut now, dt, mut k) = (0.0, 1.0 / 144.0, 0);
        let (mut last, mut worst_step, mut worst_path): (Option<Vec3>, f32, f32) = (None, 0.0, 0.0);
        while now < 19.0 {
            now += dt;
            while k < inbox.len() && inbox[k].0 <= now {
                track.push(inbox[k].1, inbox[k].0, truth(inbox[k].1));
                k += 1;
            }
            let Some(s) = track.advance(dt) else { continue };
            if now > 3.0 {
                if let Some(l) = last {
                    // Speed on screen should match the real speed.
                    let step = (s.pos.distance(l) / dt as f32 - s.vel.length()).abs();
                    worst_step = worst_step.max(step);
                }
                worst_path = worst_path.max(s.pos.distance(truth(track.play).pos));
            }
            last = Some(s.pos);
        }
        (worst_step, worst_path, track.delay())
    }

    #[test]
    fn smooth_at_200ms_rtt_with_jitter_and_loss() {
        let (step, path, delay) = simulate(0.1, 0.03, 0.05);
        println!("speed error {step:.2} m/s, path error {path:.3} m, buffer {:.0} ms", delay * 1000.0);
        assert!(step < 4.0, "visible stutter: {step} m/s");
        assert!(path < 0.3, "off the real path by {path} m");
        assert!(delay < 0.15);
    }

    #[test]
    fn clean_link_keeps_a_short_buffer() {
        let (step, path, delay) = simulate(0.02, 0.002, 0.0);
        println!("speed error {step:.2} m/s, path error {path:.3} m, buffer {:.0} ms", delay * 1000.0);
        assert!(step < 1.5 && path < 0.05 && delay < 0.07, "{step} {path} {delay}");
    }

    #[test]
    fn warps_snap_instead_of_sliding() {
        let mut t = Track::default();
        let at = |x: f32, warp| PlayerState { pos: Vec3::new(x, 0.0, 0.0), warp, ..Default::default() };
        for i in 0..20 {
            t.push(i as f64 / 60.0, i as f64 / 60.0, at(0.0, 0));
        }
        t.push(0.35, 0.35, at(500.0, 1));
        assert_eq!(t.advance(0.001).unwrap().pos.x, 500.0);
    }

    #[test]
    fn stalled_connection_stops_within_reason() {
        let mut t = Track::default();
        let s = PlayerState { vel: Vec3::X * 10.0, ..Default::default() };
        t.push(0.0, 0.0, s);
        for _ in 0..500 {
            t.advance(0.01);
        }
        assert!(t.advance(0.01).unwrap().pos.x < 2.5);
    }

    #[test]
    fn angles_take_the_short_way() {
        assert!((lerp_angle(3.0, -3.0, 0.5).abs() - std::f32::consts::PI).abs() < 1e-3);
    }
}
