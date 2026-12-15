// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! A continuous swim through the actual gaps in the reef. Negative Z is
//! away from the orthographic camera. All points are in stage coordinates.
use crate::{SabrinaEntity, V2, moves::SwimMove, v};

pub const DURATION: f32 = 5.4;
pub const ARCH: V2 = v(-11.5, 7.0);
pub const EXIT: V2 = v(10.0, 9.0);

// Keep ahead of the opaque backdrop at z = -25.
// Uniform Catmull-Rom knots. Approach the left opening head-on, swim
// behind the buttress, crest above the saddle, then pass the right columns.
fn path(start: V2, progress: f32) -> [f32; 3] {
    let points = [
        [start.x, start.y, 0.5],
        [ARCH.x, ARCH.y, -9.0],
        [-11.1, 7.0, -18.0],
        [-7.1, 8.3, -22.0],
        [-1.0, 10.6, -22.6],
        [5.0, 9.9, -23.1],
        [10.4, 8.9, -23.3],
        [13.4, 8.9, -20.6],
        [13.3, 9.2, -13.6],
        [11.9, 9.0, -5.3],
        [EXIT.x, EXIT.y, 0.5],
    ];
    let last = points.len() - 1;
    let sample = progress.clamp(0.0, 1.0) * last as f32;
    let i = (sample as usize).min(last - 1);
    let t = sample - i as f32;
    std::array::from_fn(|axis| {
        let a = points[i][axis];
        let b = points[i + 1][axis];
        let from = (b - points[i.saturating_sub(1)][axis]) * 0.5;
        let to = (points[(i + 2).min(last)][axis] - a) * 0.5;
        a + t * (from + t * (3.0 * (b - a) - 2.0 * from - to + t * (2.0 * (a - b) + from + to)))
    })
}

pub fn depth(s: &SabrinaEntity) -> f32 {
    match s.maneuver.kind {
        SwimMove::Passage { start, .. } => path(start, s.maneuver.progress)[2],
        _ => 0.5,
    }
}

// Match the reading performance's perspective on the orthographic stage.
pub fn scale(s: &SabrinaEntity) -> f32 {
    (0.04 * (depth(s) - 0.5)).exp()
}

pub(crate) fn swim(s: &mut SabrinaEntity) -> bool {
    let SwimMove::Passage { start, pitch } = s.maneuver.kind else {
        return false;
    };
    let t = s.maneuver.progress;
    let [x, y, _] = path(start, t);
    s.motion.pos = v(x, y);
    // Look ahead through each bend instead of pivoting at the waypoints.
    let [x0, y0, z0] = path(start, t - 0.035);
    let [x1, y1, z1] = path(start, t + 0.035);
    let horizontal = (x1 - x0).hypot(z1 - z0);
    let slope = (y1 - y0).atan2(horizontal);
    let blend = |u: f32| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let enter = blend(t / 0.12);
    let leave = blend((t - 0.86) / 0.14);
    s.swimming.pitch = (pitch + (slope - pitch) * enter) * (1.0 - leave);
    if t >= 0.5 {
        s.swimming.facing = -1.0;
        s.swimming.yaw = -std::f32::consts::PI;
    }
    s.motion.velocity = v(0.0, 0.0);
    true
}

pub fn yaw(s: &SabrinaEntity, normal: f32) -> f32 {
    let SwimMove::Passage { start, .. } = s.maneuver.kind else {
        return normal;
    };
    let t = s.maneuver.progress;
    let [x0, _, z0] = path(start, t - 0.035);
    let [x1, _, z1] = path(start, t + 0.035);
    let heading = (z0 - z1).atan2(x1 - x0);
    let blend = (t.min(1.0 - t) / 0.13).clamp(0.0, 1.0);
    // Pick the entry turn once relative to the opening, even if the
    // starting yaw is halfway through changing direction.
    let origin = if t < 0.13 && normal < -std::f32::consts::FRAC_PI_2 {
        normal + std::f32::consts::TAU
    } else {
        normal
    };
    origin + (heading - origin) * blend * blend * (3.0 - 2.0 * blend)
}
