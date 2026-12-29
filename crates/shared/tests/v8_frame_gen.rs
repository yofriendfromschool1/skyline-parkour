//! V8 Milestone 3 tests: Native GPU 2x Motion-Vector Frame Generation optical-flow
//! interpolation math, disocclusion rejection, screen-border fallback, and 2x pacing.

use shared::glam::{Vec2, Vec3};

/// Pure-Rust mirror of `frame_gen.wesl::interpolate_mid` on a synthetic 2D RGBA+depth+MV image.
struct FrameBuf {
    w: usize,
    h: usize,
    color: Vec<Vec3>,
    depth: Vec<f32>,
    mv: Vec<Vec2>,
}

impl FrameBuf {
    fn new(w: usize, h: usize, bg: Vec3, bg_depth: f32) -> Self {
        Self {
            w,
            h,
            color: vec![bg; w * h],
            depth: vec![bg_depth; w * h],
            mv: vec![Vec2::ZERO; w * h],
        }
    }

    fn set_rect(&mut self, rect: [usize; 4], color: Vec3, depth: f32, mv: Vec2) {
        let [x0, y0, x1, y1] = rect;
        for y in y0.min(self.h)..y1.min(self.h) {
            for x in x0.min(self.w)..x1.min(self.w) {
                let i = y * self.w + x;
                self.color[i] = color;
                self.depth[i] = depth;
                self.mv[i] = mv;
            }
        }
    }

    fn sample_color(&self, uv: Vec2) -> Vec3 {
        let fx = (uv.x.clamp(0.0, 1.0) * (self.w as f32 - 1.0)).clamp(0.0, self.w as f32 - 1.001);
        let fy = (uv.y.clamp(0.0, 1.0) * (self.h as f32 - 1.0)).clamp(0.0, self.h as f32 - 1.001);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let c00 = self.color[y0 * self.w + x0];
        let c10 = self.color[y0 * self.w + (x0 + 1).min(self.w - 1)];
        let c01 = self.color[(y0 + 1).min(self.h - 1) * self.w + x0];
        let c11 = self.color[(y0 + 1).min(self.h - 1) * self.w + (x0 + 1).min(self.w - 1)];
        c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
    }

    fn sample_depth(&self, uv: Vec2) -> f32 {
        let x = ((uv.x.clamp(0.0, 1.0) * self.w as f32) as usize).min(self.w - 1);
        let y = ((uv.y.clamp(0.0, 1.0) * self.h as f32) as usize).min(self.h - 1);
        self.depth[y * self.w + x]
    }

    fn sample_mv(&self, uv: Vec2) -> Vec2 {
        let x = ((uv.x.clamp(0.0, 1.0) * self.w as f32) as usize).min(self.w - 1);
        let y = ((uv.y.clamp(0.0, 1.0) * self.h as f32) as usize).min(self.h - 1);
        self.mv[y * self.w + x]
    }
}

fn luma(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.299, 0.587, 0.114))
}

fn interpolate_pixel(prev: &FrameBuf, curr: &FrameBuf, uv: Vec2, t: f32) -> Vec3 {
    let step = Vec2::new(1.5 / curr.w as f32, 1.5 / curr.h as f32);
    let mut best_d = -1.0f32;
    let mut mv = curr.sample_mv(uv);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let q = (uv + Vec2::new(dx as f32, dy as f32) * step).clamp(Vec2::ZERO, Vec2::ONE);
            let d = curr.sample_depth(q);
            if d > best_d {
                best_d = d;
                mv = curr.sample_mv(q);
            }
        }
    }
    let uv_prev = uv - mv * t;
    let uv_curr = uv + mv * (1.0 - t);
    let ok_prev = uv_prev.cmpge(Vec2::splat(0.001)).all() && uv_prev.cmple(Vec2::splat(0.999)).all();
    let ok_curr = uv_curr.cmpge(Vec2::splat(0.001)).all() && uv_curr.cmple(Vec2::splat(0.999)).all();
    let c_prev = prev.sample_color(uv_prev);
    let c_curr = curr.sample_color(uv_curr);
    if !ok_prev && ok_curr {
        return c_curr;
    }
    if ok_prev && !ok_curr {
        return c_prev;
    }
    let d_prev = prev.sample_depth(uv_prev);
    let d_curr = curr.sample_depth(uv_curr);
    let mv_curr = curr.sample_mv(uv_curr);
    let d_max = d_prev.max(d_curr).max(1e-5);
    let d_rel = (d_prev - d_curr).abs() / d_max;
    let mv_err = (mv_curr - mv).length();
    let c_diff = (luma(c_prev) - luma(c_curr)).abs();
    let w_curr = if d_rel > 0.20 || (mv_err > 0.018 && c_diff > 0.14) {
        if d_prev > d_curr {
            0.94
        } else if d_curr > d_prev {
            0.06
        } else {
            0.5
        }
    } else {
        t
    };
    c_prev.lerp(c_curr, w_curr)
}

#[test]
fn bidirectional_optical_flow_places_moving_vehicle_cleanly_at_midpoint() {
    let (w, h) = (64, 64);
    let bg = Vec3::new(0.10, 0.12, 0.16);
    let car = Vec3::new(0.95, 0.20, 0.08);

    // Frame R_{k-1}: red car occupies x = [16..28].
    let mut prev = FrameBuf::new(w, h, bg, 0.10);
    prev.set_rect([16, 24, 28, 40], car, 0.80, Vec2::ZERO);

    // Frame R_k: car moved +8 pixels right to x = [24..36] (mv.x = +8/64 = +0.125).
    let mv = Vec2::new(8.0 / w as f32, 0.0);
    let mut curr = FrameBuf::new(w, h, bg, 0.10);
    curr.set_rect([24, 24, 36, 40], car, 0.80, mv);

    // At midpoint t = 0.5, the car center should be at x = 26 (midway between 22 and 30)!
    let mid_uv = Vec2::new(26.0 / w as f32, 32.0 / h as f32);
    let sample = interpolate_pixel(&prev, &curr, mid_uv, 0.5);
    assert!(
        sample.distance(car) < 0.05,
        "interpolated car midpoint should stay sharp red, got {sample:?}"
    );

    // Disoccluded background behind the car at x = 18 (was covered in prev, revealed in curr)
    // must recover clean background without red ghosting!
    let disocc_uv = Vec2::new(18.0 / w as f32, 32.0 / h as f32);
    let bg_sample = interpolate_pixel(&prev, &curr, disocc_uv, 0.5);
    assert!(
        bg_sample.distance(bg) < 0.12,
        "disoccluded trail behind moving car must not ghost red: got {bg_sample:?}"
    );
}

#[test]
fn camera_pan_border_fallback_avoids_edge_smear() {
    let (w, h) = (64, 64);
    let sky_l = Vec3::new(0.25, 0.55, 0.90);
    let sky_r = Vec3::new(0.85, 0.75, 0.60);
    let mut prev = FrameBuf::new(w, h, sky_l, 0.01);
    let mut curr = FrameBuf::new(w, h, sky_r, 0.01);
    // Fast camera pan right -> everything shifts left by mv.x = -0.10.
    let pan = Vec2::new(-0.10, 0.0);
    prev.mv.fill(pan);
    curr.mv.fill(pan);

    // Right edge (uv.x = 0.98): uv_curr = 0.98 - 0.05 = 0.93 (in bounds),
    // uv_prev = 0.98 + 0.05 = 1.03 (out of bounds) -> cleanly uses curr!
    let edge = interpolate_pixel(&prev, &curr, Vec2::new(0.98, 0.5), 0.5);
    assert!(edge.distance(sky_r) < 0.02, "border must fall back to in-bounds curr: {edge:?}");
}

#[test]
fn two_x_frame_generation_order_is_strictly_monotonic() {
    // Verify presentation timestamps with 2-frame bootstrap:
    // Frame 0: render R_0, show R_0 (0.0)
    // Frame 1: render R_1, show I_0.5 (0.5)
    // Frame 2: skip render, show R_1 (1.0)
    // Frame 3: render R_2, show I_1.5 (1.5)
    // Frame 4: skip render, show R_2 (2.0) ...
    let mut presented_t = Vec::new();
    let mut primed = 0u8;
    let mut even_render = true;
    let mut rendered_idx = 0usize;
    for frame in 0..10 {
        let reset = frame == 0;
        if reset {
            primed = 0;
        }
        let even = if reset || primed < 2 { true } else { !even_render };
        even_render = even;
        let t = if even {
            primed = primed.saturating_add(1).min(2);
            if frame == 0 {
                0.0
            } else {
                rendered_idx += 1;
                rendered_idx as f32 - 0.5
            }
        } else {
            rendered_idx as f32
        };
        presented_t.push(t);
    }
    assert_eq!(presented_t, vec![0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5]);
    assert!(
        presented_t.windows(2).all(|w| w[1] > w[0]),
        "timestamps must strictly increase: {presented_t:?}"
    );
}
