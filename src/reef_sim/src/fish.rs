// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Steering and swimming for the bounded fish population.
use crate::*;

pub fn fish_swimming(world: &mut World, dt: f32) {
    swim(world, dt, !world.sabrina.maneuver.passing());
}

pub(crate) fn scenery_fish_swimming(world: &mut World, dt: f32) {
    swim(world, dt, false);
}

// In Scratch the phase advanced four degrees per tick. One pixel of travel
// there corresponds to 0.06 units on the reef.
const STEP_SCALE: f32 = 0.06 / 4.0_f32.to_radians();

// Start turning before the hard bounds so there's room to round the bend.
const TURN_X: f32 = 12.3;
const TURN_BOTTOM: f32 = 3.8;
const TURN_TOP: f32 = 14.3;

fn stride(swimming: &FishSwimming) -> f32 {
    // The fish pushes through one half of a bend and glides through the other.
    swimming.base_step + 1.0 + swimming.surge * swimming.phase.sin()
}

pub(crate) fn cruise_speed(swimming: &FishSwimming) -> f32 {
    stride(swimming) * swimming.cadence * STEP_SCALE
}

fn cruise(fish: &mut FishEntity, rng: &mut Rng, dt: f32) -> V2 {
    let s = &mut fish.swimming;
    s.turn_in -= dt;
    if s.turn_in <= 0.0 {
        s.surge = rng.range(-1.0, 1.0);
        s.turn_in = rng.range(4.0, 9.0);
    }

    // Scratch turned the fish by 2° × stride × sin(phase) each tick.
    // Accumulate that turn so the fish swims in loops, not just side to side.
    let pos = fish.motion.pos;
    let previous = s.phase;
    s.phase += s.cadence * dt;
    let at_edge = pos.x.abs() > TURN_X || !(TURN_BOTTOM..=TURN_TOP).contains(&pos.y);
    if !at_edge && fish.contact.turn_time <= 0.0 {
        s.cruise_heading += 0.5 * stride(s) * (s.phase.cos() - previous.cos());
    }
    let (dy, dx) = s.cruise_heading.sin_cos();
    let mut course = v(dx, dy);
    // Keep some sideways motion so the fish doesn't retrace its path.
    if pos.x.abs() > TURN_X && pos.x * dx > 0.0 {
        course.x = -pos.x.signum() * dx.abs().max(0.65);
        course.y += rng.range(-0.25, 0.25);
        s.turn_in = 6.0;
    }
    if (pos.y > TURN_TOP && course.y > 0.0) || (pos.y < TURN_BOTTOM && course.y < 0.0) {
        course.y = -course.y.signum() * course.y.abs().max(0.65);
    }
    if course != v(dx, dy) {
        s.cruise_heading = course.y.atan2(course.x);
        course = course.unit();
    }
    let bob = 0.4 * s.phase.cos() * s.cadence * STEP_SCALE;
    let margin = v(
        pos.x.clamp(-TURN_X, TURN_X),
        pos.y.clamp(TURN_BOTTOM, TURN_TOP),
    );
    let inward = margin - pos;
    course * cruise_speed(s) + v(2.5 * inward.x, bob + 2.0 * inward.y)
}

pub(crate) fn follows_song(world: &World, fish: &FishEntity) -> bool {
    fish.life.active
        && fish.rescue.teleport <= 0.0
        && fish.rescue.wave_flow <= 0.0
        && song_reaches(world, fish.motion.pos)
}

fn swim(world: &mut World, dt: f32, interact_with_sabrina: bool) {
    let make_room = interact_with_sabrina && !world.sabrina.song.active && hungry(world) == 0;
    // Fish share a random stream, so their update order matters for replays.
    for i in 0..FISH_COUNT {
        let mut fish = world.fish[i];
        if !fish.life.active {
            continue;
        }
        fish.rescue.wave_flow = (fish.rescue.wave_flow - dt).max(0.0);
        let drag = if fish.rescue.wave_flow > 0.0 {
            1.25
        } else {
            3.5
        };
        fish.contact.impulse = fish.contact.impulse * (-drag * dt).exp();
        fish.contact.turn_time = (fish.contact.turn_time - dt).max(0.0);
        fish.appearance.birth = (fish.appearance.birth + dt).min(1.0);
        fish.rescue.shield = (fish.rescue.shield - dt).max(0.0);
        if fish.rescue.teleport > 0.0 {
            fish.rescue.teleport = (fish.rescue.teleport - dt).max(0.0);
            let u = 1.0 - fish.rescue.teleport / 1.2;
            let u = u * u * (3.0 - 2.0 * u);
            fish.motion.pos = fish.rescue.teleport_from * (1.0 - u) + fish.rescue.teleport_to * u;
            world.fish[i] = fish;
            continue;
        }
        let mut desired_velocity = cruise(&mut fish, &mut world.rng, dt);
        for jellyfish in &world.jelly {
            if dangerous(jellyfish) {
                let away = fish.motion.pos - jellyfish.motion.pos;
                let d = away.length();
                if d < 3.4 {
                    desired_velocity = desired_velocity + away.unit() * (3.4 - d) * 0.8
                }
            }
        }
        let hearing = interact_with_sabrina && follows_song(world, &fish);
        if hearing {
            let radius = song_radius(world);
            let wake = if world.sabrina.motion.velocity.length() > 0.4 {
                world.sabrina.motion.velocity.unit() * -(radius * 0.22).min(1.4)
            } else {
                v(0.0, 0.0)
            };
            let angle = fish.swimming.phase + world.session.time * 0.22;
            let slot = world.sabrina.motion.pos
                + wake
                + v(
                    angle.cos() * (radius * 0.40).min(1.5 + 0.18 * fish.appearance.species as f32),
                    angle.sin() * (radius * 0.30).min(1.0 + 0.12 * fish.appearance.species as f32),
                );
            let pull = slot - fish.motion.pos;
            let pulse = 0.85 + 0.15 * (world.session.time * 2.2 + fish.swimming.phase).sin();
            desired_velocity = desired_velocity * (1.0 - world.sabrina.song.strength * 0.85)
                + (pull.unit() * (pull.length() * 2.0).min(3.8) * pulse
                    + world.sabrina.motion.velocity * 1.05)
                    * world.sabrina.song.strength;
        } else if make_room {
            let away = fish.motion.pos - world.sabrina.motion.pos;
            if away.length() < 1.5 {
                desired_velocity = desired_velocity + away.unit() * 2.5;
            }
        }

        let rescued = track_escort(world, &mut fish, hearing, dt);
        steer(&mut fish, desired_velocity, hearing, dt);
        world.fish[i] = fish;
        if rescued {
            award_rescue(world, i);
        }
    }
}

// Only a continuous escort from danger to safety counts as a rescue.
fn track_escort(world: &World, fish: &mut FishEntity, hearing: bool, dt: f32) -> bool {
    let rescue = &mut fish.rescue;
    if !hearing {
        rescue.song_escort = 0.0;
        rescue.song_risk_cycle = -1;
        return false;
    }
    // Song spacing uses this timer even in Aquarium mode.
    rescue.song_escort += dt;
    if world.session.water != Water::Visit {
        return false;
    }
    let cycle = world.session.cycle;
    if threat_distance(world, fish.motion.pos) < 4.0 {
        rescue.song_risk_cycle = cycle;
    }
    rescue.song_escort >= 1.0
        && rescue.song_risk_cycle == cycle
        && rescue.rescued_cycle != cycle
        && clear_of_visitors(world, fish.motion.pos)
}

fn steer(fish: &mut FishEntity, desired_velocity: V2, hearing: bool, dt: f32) {
    let mut heading = fish.motion.direction.y.atan2(fish.motion.direction.x);
    let target = desired_velocity.y.atan2(desired_velocity.x);
    let change = (target - heading).sin().atan2((target - heading).cos());
    let turn_rate = 1.35
        + if hearing { 1.85 } else { 0.0 }
        + if fish.contact.turn_time > 0.0 {
            1.1
        } else {
            0.0
        };
    heading += change.clamp(-turn_rate * dt, turn_rate * dt);
    fish.motion.direction = v(heading.cos(), heading.sin());
    let mut desired_speed = desired_velocity
        .length()
        .clamp(0.55, if hearing { 6.8 } else { 3.8 });
    desired_speed *= 1.0 - 0.48 * (change.abs() / 1.5).min(1.0);
    fish.swimming.speed +=
        (desired_speed - fish.swimming.speed) * (dt * if hearing { 3.5 } else { 1.8 }).min(1.0);
    fish.swimming.tail_phase += dt * (6.0 + fish.swimming.speed * 5.0);
    let thrust = 1.0 + 0.08 * (fish.swimming.tail_phase * 2.0).sin();
    fish.motion.velocity =
        fish.motion.direction * (fish.swimming.speed * thrust) + fish.contact.impulse;
    fish.motion.pos = bounds(fish.motion.pos + fish.motion.velocity * dt);
}
