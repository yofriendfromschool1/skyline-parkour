//! V9 Milestone 2 verification tests for razor-sharp Frame Generation math & shader invariants.

use glam::{Mat4, Quat, Vec3};

#[test]
fn analytical_midpoint_reprojection_eliminates_rotation_and_translation_blur() {
    let f = 1.0 / (90f32.to_radians() * 0.5).tan();
    let proj = Mat4::from_cols_array(&[
        f / (16.0 / 9.0), 0.0, 0.0, 0.0,
        0.0, f, 0.0, 0.0,
        0.0, 0.0, 0.0, -1.0,
        0.0, 0.0, 0.04, 0.0,
    ]);
    let p0 = Vec3::new(10.0, 24.0, -8.0);
    let r0 = Quat::from_rotation_y(0.10);
    let p1 = Vec3::new(10.45, 24.02, -8.65);
    let r1 = Quat::from_rotation_y(0.36); // Fast ~15° single-frame flick!

    let prev_vp = proj * (Mat4::from_rotation_translation(r0, p0)).inverse();
    let curr_vp = proj * (Mat4::from_rotation_translation(r1, p1)).inverse();
    let mid_vp = proj * (Mat4::from_rotation_translation(r0.slerp(r1, 0.5), p0.lerp(p1, 0.5))).inverse();
    let mid_to_prev = prev_vp * mid_vp.inverse();
    let mid_to_curr = curr_vp * mid_vp.inverse();
    let curr_to_prev = prev_vp * curr_vp.inverse();

    let project = |m: Mat4, p: Vec3| {
        let c = m * p.extend(1.0);
        c.truncate() / c.w
    };

    // Static skyline points at various depths must reproject back to exact sub-pixel coordinates.
    for pt in [
        Vec3::new(12.0, 24.0, -25.0),
        Vec3::new(4.0, 30.0, -60.0),
        Vec3::new(-18.0, 12.0, -90.0),
        Vec3::new(22.0, 48.0, -140.0),
    ] {
        let mid_ndc = project(mid_vp, pt);
        let prev_gt = project(prev_vp, pt);
        let curr_gt = project(curr_vp, pt);
        let prev_re = project(mid_to_prev, mid_ndc);
        let curr_re = project(mid_to_curr, mid_ndc);
        let c2p_re = project(curr_to_prev, curr_gt);
        assert!((prev_re.truncate() - prev_gt.truncate()).length() * 1280.0 < 0.5);
        assert!((curr_re.truncate() - curr_gt.truncate()).length() * 1280.0 < 0.5);
        assert!((c2p_re.truncate() - prev_gt.truncate()).length() * 1280.0 < 0.5);
    }
}
