// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Soft body contacts and pose-based collision shapes.
use crate::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Capsule {
    pub a: V2,
    pub b: V2,
    pub radius: f32,
}

#[test]
fn bounds_never_reject_intersecting_capsules() {
    for i in 0..4096 {
        let t = i as f32 * 0.17;
        let a = cap(
            v(t.sin(), t.cos()),
            v((t * 0.7).cos(), (t * 1.3).sin()),
            0.2,
        );
        let b = cap(
            v((t * 0.3).sin() * 3.0, (t * 0.5).cos()),
            v((t * 0.9).cos(), (t * 0.4).sin() * 3.0),
            0.4,
        );
        if contact_gap(a, b) < 0.0 {
            assert!(bounds_overlap(a, b));
        }
    }
}

fn cap(a: V2, b: V2, radius: f32) -> Capsule {
    Capsule { a, b, radius }
}

fn closest(a: Capsule, b: Capsule) -> (V2, V2) {
    // Clamp both segment parameters, including zero-length and parallel segments.
    let d1 = a.b - a.a;
    let d2 = b.b - b.a;
    let r = a.a - b.a;
    let aa = d1.dot(d1);
    let ee = d2.dot(d2);
    let ff = d2.dot(r);
    let mut sabrina = 0.0;
    let mut t;
    if aa < 1e-8 && ee < 1e-8 {
        return (a.a, b.a);
    }
    if aa < 1e-8 {
        t = (ff / ee).clamp(0.0, 1.0)
    } else {
        let c = d1.dot(r);
        if ee < 1e-8 {
            sabrina = (-c / aa).clamp(0.0, 1.0);
            t = 0.0
        } else {
            let bb = d1.dot(d2);
            let denom = aa * ee - bb * bb;
            if denom > 1e-8 {
                sabrina = ((bb * ff - c * ee) / denom).clamp(0.0, 1.0)
            }
            t = (bb * sabrina + ff) / ee;
            if t < 0.0 {
                t = 0.0;
                sabrina = (-c / aa).clamp(0.0, 1.0)
            } else if t > 1.0 {
                t = 1.0;
                sabrina = ((bb - c) / aa).clamp(0.0, 1.0)
            }
        }
    }
    (a.a + d1 * sabrina, b.a + d2 * t)
}

pub(crate) fn impulse(fish: &mut FishEntity, change: V2, normal: V2) {
    fish.contact.impulse = fish.contact.impulse + change;
    let speed = fish.contact.impulse.length();
    if speed > 6.0 {
        fish.contact.impulse = fish.contact.impulse * (6.0 / speed)
    }
    fish.motion.velocity = fish.motion.velocity + change;
    fish.contact.turn_time = 0.65;
    let escape = fish.motion.direction + normal * 1.8;
    fish.swimming.cruise_heading = escape.y.atan2(escape.x);
    fish.swimming.turn_in = fish.swimming.turn_in.max(1.2);
}

fn fallback(a: usize, b: usize) -> V2 {
    let angle = ((a * 73 + b * 151) % 360) as f32 * 0.0174532925;
    v(angle.cos(), angle.sin())
}

fn raw_arm_sample(sabrina: &SabrinaEntity, index: usize) -> [f32; 3] {
    let poses = &crate::generated_contacts::ARMS[sabrina_pose(sabrina) as usize];
    let sample = sabrina_pose_phase(sabrina) * 31.0;
    let frame = (sample as usize).min(30);
    let blend = sample - frame as f32;
    let a = poses[frame][index];
    let b = poses[frame + 1][index];
    [
        a[0] + (b[0] - a[0]) * blend,
        a[1] + (b[1] - a[1]) * blend,
        a[2] + (b[2] - a[2]) * blend,
    ]
}

fn arm_sample(sabrina: &SabrinaEntity, index: usize) -> [f32; 3] {
    let point = raw_arm_sample(sabrina, index);
    let (axis, angle) = arm_rotation(sabrina, index < 3);
    if angle == 0.0 {
        return point;
    }
    // Samples are left shoulder/elbow/hand, right shoulder/elbow/hand, right palm.
    let shoulder = raw_arm_sample(sabrina, if index < 3 { 0 } else { 3 });
    let offset = [
        point[0] - shoulder[0],
        point[1] - shoulder[1],
        point[2] - shoulder[2],
    ];
    let cross = [
        axis[1] * offset[2] - axis[2] * offset[1],
        axis[2] * offset[0] - axis[0] * offset[2],
        axis[0] * offset[1] - axis[1] * offset[0],
    ];
    let dot = axis[0] * offset[0] + axis[1] * offset[1] + axis[2] * offset[2];
    // Rodrigues' formula rotates about the shoulder, matching the rendered arm.
    std::array::from_fn(|i| {
        shoulder[i]
            + offset[i] * angle.cos()
            + cross[i] * angle.sin()
            + axis[i] * dot * (1.0 - angle.cos())
    })
}

pub fn sabrina_palm_offset() -> f32 {
    crate::generated_contacts::PALM_OFFSET
}

// Follow the same bank, pitch and yaw as the rendered skeleton.
pub(crate) fn projected_offset(s: &SabrinaEntity, [x, y, z]: [f32; 3]) -> CrystalOrbit {
    let yz = v(y, z).rotate(s.maneuver.roll());
    let xy = v(x, yz.x).rotate(visual_pitch(s));
    let yaw = sabrina_visual_yaw(s);
    CrystalOrbit {
        offset: v(xy.x * yaw.cos() + yz.y * yaw.sin(), xy.y),
        depth: yz.y * yaw.cos() - xy.x * yaw.sin(),
    }
}

fn project(s: &SabrinaEntity, point: [f32; 3]) -> CrystalOrbit {
    let relative = projected_offset(s, point);
    CrystalOrbit {
        offset: s.motion.pos + relative.offset,
        depth: 0.5 + relative.depth,
    }
}

pub fn sabrina_palm(sabrina: &SabrinaEntity) -> CrystalOrbit {
    project(sabrina, arm_sample(sabrina, 6))
}

pub fn fish_body(fish: &FishEntity) -> Capsule {
    let size = fish.appearance.size * (0.3 + 0.7 * fish.appearance.birth);
    let axis = fish.motion.direction.unit();
    cap(
        fish.motion.pos - axis * (0.38 * size),
        fish.motion.pos + axis * (0.23 * size),
        0.43 * size,
    )
}

pub fn sabrina_body(sabrina: &SabrinaEntity) -> [Capsule; 16] {
    let point = |p: V2| project(sabrina, [p.x, p.y, 0.0]).offset;
    let shape = |a, b, r| cap(point(a), point(b), r);
    let mut body = [Capsule::default(); 16];
    body[0] = shape(v(0.82, 0.95), v(0.65, 0.72), 0.32);
    body[1] = shape(v(0.65, 0.72), v(0.0, 0.0), 0.40);
    let rest = [
        v(0.0, 0.0),
        v(-0.4224, -0.14784),
        v(-0.88704, -0.261888),
        v(-1.35168, -0.29568),
        v(-1.73184, -0.2112),
        v(-2.04864, -0.06336),
        v(-2.28096, 0.04224),
    ];
    let radii = [0.38, 0.35, 0.30, 0.26, 0.22, 0.20];
    let swimming = sabrina.motion.velocity.length() > 0.864
        && !sabrina.song.active
        && !sabrina.wave.active
        && !sabrina.wave.charging
        && sabrina.throw_time < 0.0
        && sabrina.vitality.stunned <= 0.0
        && sabrina.vitality.hurt_flash <= 0.0;
    let effort = if swimming { 1.0 } else { 0.75 };
    let phase = sabrina_pose_phase(sabrina) * 6.2831853;
    let mut angle = 0.0;
    let speed = (sabrina.motion.velocity.length() / 7.2).min(1.0);
    let resting = ((sabrina.swimming.pitch - 0.2) / 0.45).clamp(0.0, 1.0)
        * (1.0 - (speed * 2.0).clamp(0.0, 1.0));
    let mut end = v(0.0, 0.0);
    for i in 0..6 {
        if i < 2 {
            angle += sabrina.maneuver.tail_bend(i);
        }
        angle += if i == 0 {
            0.30
        } else if i == 1 {
            0.10
        } else {
            0.0
        } * resting;
        angle += effort * (0.13 + 0.028 * i as f32) * (phase - i as f32 * 0.72).sin();
        let next = end
            + (rest[i + 1] - rest[i]).rotate(angle) * crate::generated_contacts::TAIL_LENGTH_SCALE;
        body[i + 2] = shape(end, next, radii[i]);
        end = next;
    }
    let fan = angle + 0.26 * effort * (phase - 4.1).sin();
    let tip = fan + 0.20 * effort * (phase - 4.7).sin();
    for side in 0..2 {
        let sign = if side == 0 { 1.0 } else { -1.0 };
        let length = crate::generated_contacts::TAIL_LENGTH_SCALE;
        let middle = end + v(-0.4224 * length, sign * 0.4224).rotate(fan);
        let edge = middle + v(-0.38016 * length, sign * 0.2112).rotate(tip);
        body[8 + side * 2] = shape(end, middle, 0.22);
        body[9 + side * 2] = shape(middle, edge, 0.20);
    }
    let arm_point = |index| project(sabrina, arm_sample(sabrina, index)).offset;
    for side in 0..2 {
        body[12 + side * 2] = cap(arm_point(side * 3), arm_point(side * 3 + 1), 0.16);
        body[13 + side * 2] = cap(arm_point(side * 3 + 1), arm_point(side * 3 + 2), 0.14);
    }
    body
}

/// Head, torso and both arms: the parts that push water during a wave.
pub fn sabrina_upper_body(sabrina: &SabrinaEntity) -> [Capsule; 6] {
    let body = sabrina_body(sabrina);
    [body[0], body[1], body[12], body[13], body[14], body[15]]
}

pub fn jelly_scale(jellyfish: &JellyEntity) -> f32 {
    0.95 + 0.9 * (1.0 - (-0.07 * jellyfish.behaviour.eaten as f32).exp())
}

pub fn contact_displacement(moving: Capsule, solid: Capsule) -> V2 {
    let (a, b) = closest(moving, solid);
    let delta = a - b;
    let distance = delta.length();
    let overlap = moving.radius + solid.radius - distance;
    if overlap <= 0.0 {
        return v(0.0, 0.0);
    }
    let mut normal = if distance > 0.0001 {
        delta * (1.0 / distance)
    } else {
        ((moving.a + moving.b) - (solid.a + solid.b)).unit()
    };
    if normal.length() < 0.1 {
        normal = v(1.0, 0.0)
    }
    normal * (overlap + 0.002)
}

pub fn jelly_body(jellyfish: &JellyEntity) -> [Capsule; 3] {
    let size = jelly_scale(jellyfish);
    let p = |x, y| jellyfish.motion.pos + v(x, y) * size;
    [
        cap(p(0.0, 0.05), p(0.0, 0.38), 0.90 * size),
        cap(p(-0.42, -0.3), p(-0.42, -1.25), 0.40 * size),
        cap(p(0.42, -0.3), p(0.42, -1.25), 0.40 * size),
    ]
}

pub fn contact_gap(a: Capsule, b: Capsule) -> f32 {
    let (p, q) = closest(a, b);
    (p - q).length() - a.radius - b.radius
}

fn bounds_overlap(a: Capsule, b: Capsule) -> bool {
    let radius = a.radius + b.radius;
    a.a.x.min(a.b.x) <= b.a.x.max(b.b.x) + radius
        && b.a.x.min(b.b.x) <= a.a.x.max(a.b.x) + radius
        && a.a.y.min(a.b.y) <= b.a.y.max(b.b.y) + radius
        && b.a.y.min(b.b.y) <= a.a.y.max(a.b.y) + radius
}

pub fn soft_contacts(world: &mut World) {
    contacts(world, !world.sabrina.maneuver.passing());
}

pub(crate) fn scenery_fish_contacts(world: &mut World) {
    contacts(world, false);
}

fn contacts(world: &mut World, interact_with_sabrina: bool) {
    let body = interact_with_sabrina.then(|| sabrina_body(&world.sabrina));
    let mut shapes = world.fish.map(|fish| fish_body(&fish));
    // Repeated, stable-order passes resolve overlap without changing rescue scores.
    for _ in 0..6 {
        let mut corrected = false;
        for i in 0..FISH_COUNT {
            let mut a = world.fish[i];
            if !a.life.active || a.rescue.teleport > 0.0 {
                continue;
            }
            for jellyfish in i + 1..FISH_COUNT {
                let b = &mut world.fish[jellyfish];
                if !b.life.active || b.rescue.teleport > 0.0 {
                    continue;
                }
                let ca = shapes[i];
                let cb = shapes[jellyfish];
                if !bounds_overlap(ca, cb) {
                    continue;
                }
                let (p, q) = closest(ca, cb);
                let delta = p - q;
                let radius = ca.radius + cb.radius;
                if delta.dot(delta) >= radius * radius {
                    continue;
                }
                corrected = true;
                let side = if (a.motion.pos.y - b.motion.pos.y).abs() > 0.1 {
                    (a.motion.pos.y - b.motion.pos.y).signum()
                } else {
                    1.0
                };
                // Clear the full vertical capsule extents without a bouncing impulse.
                let top = |c: Capsule| c.a.y.max(c.b.y) + c.radius;
                let bottom = |c: Capsule| c.a.y.min(c.b.y) - c.radius;
                let gap = if side > 0.0 {
                    top(cb) - bottom(ca)
                } else {
                    top(ca) - bottom(cb)
                } + 0.02;
                let old = a.motion.pos;
                a.motion.pos = bounds(a.motion.pos + v(0.0, side * gap * 0.5));
                let moved = (a.motion.pos.y - old.y).abs();
                let old = b.motion.pos;
                b.motion.pos = bounds(b.motion.pos - v(0.0, side * (gap - moved)));
                let moved_b = (b.motion.pos.y - old.y).abs();
                a.motion.pos =
                    bounds(a.motion.pos + v(0.0, side * (gap - moved - moved_b).max(0.0)));
                shapes[i] = fish_body(&a);
                shapes[jellyfish] = fish_body(b);
            }
            for &capsule in body.iter().flatten() {
                let ca = shapes[i];
                if !bounds_overlap(ca, capsule) {
                    continue;
                }
                let (p, q) = closest(ca, capsule);
                let delta = p - q;
                let radius = ca.radius + capsule.radius;
                let squared = delta.dot(delta);
                if squared >= radius * radius {
                    continue;
                }
                let distance = squared.sqrt();
                let penetration = radius - distance;
                corrected = true;
                let normal = if distance > 0.0001 {
                    delta * (1.0 / distance)
                } else {
                    fallback(i, 97)
                };
                a.motion.pos = bounds(a.motion.pos + normal * (penetration + 0.002).min(0.55));
                shapes[i] = fish_body(&a);
                let closing = (a.motion.velocity - world.sabrina.motion.velocity).dot(normal);
                if closing < 0.0 {
                    impulse(&mut a, normal * (-1.08 * closing), normal)
                }
            }
            world.fish[i] = a;
        }
        if !corrected {
            break;
        }
    }
}
