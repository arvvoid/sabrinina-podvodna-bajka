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

// One Scratch tick advanced the phase by four degrees. Scale its pixel steps
// to the reef and slow the clock so a tight bend still fits a fish's length.
const STEP_SCALE: f32 = 0.06 / 4.0_f32.to_radians();

fn stride(swimming: &FishSwimming) -> f32 {
    // Interpolate through the clone's original [base, base + 2] speed range.
    // On one half of a bend the fish propels itself, on the other it glides.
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

    // Integrate the original clockwise turn of 2° × stride × sin(phase).
    // The difference of cosines integrates the sine over the step, so the
    // heading accumulates into loops instead of wobbling about a fixed axis.
    let pos = fish.motion.pos;
    let previous = s.phase;
    s.phase += s.cadence * dt;
    let at_edge = pos.x.abs() > 12.3 || pos.y > 14.3 || pos.y < 3.8;
    if !at_edge && fish.contact.turn_time <= 0.0 {
        s.cruise_heading += 0.5 * stride(s) * (s.phase.cos() - previous.cos());
    }
    let (dy, dx) = s.cruise_heading.sin_cos();
    let mut course = v(dx, dy);
    // Start the return early enough for the turn-rate limit to round it off.
    // Keep the tangential component so passing a wall needn't retrace a path.
    if pos.x.abs() > 12.3 && pos.x * dx > 0.0 {
        course.x = -pos.x.signum() * dx.abs().max(0.65);
        course.y += rng.range(-0.25, 0.25);
        s.turn_in = 6.0;
    }
    if (pos.y > 14.3 && course.y > 0.0) || (pos.y < 3.8 && course.y < 0.0) {
        course.y = -course.y.signum() * course.y.abs().max(0.65);
    }
    if course != v(dx, dy) {
        s.cruise_heading = course.y.atan2(course.x);
        course = course.unit();
    }
    let bob = 0.4 * s.phase.cos() * s.cadence * STEP_SCALE;
    let margin = v(pos.x.clamp(-12.3, 12.3), pos.y.clamp(3.8, 14.3));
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
    // Preserve slot order for the shared random stream. Free swimmers follow
    // their own courses even when their paths cross in the plane of the reef.
    for i in 0..FISH_COUNT {
        let mut fish = world.fish[i];
        if !fish.life.active {
            continue;
        }
        fish.rescue.wave_flow = (fish.rescue.wave_flow - dt).max(0.0);
        fish.contact.impulse = fish.contact.impulse
            * (-(if fish.rescue.wave_flow > 0.0 {
                1.25
            } else {
                3.5
            }) * dt)
                .exp();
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
        let away = fish.motion.pos - world.sabrina.motion.pos;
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
        } else if interact_with_sabrina
            && !world.sabrina.song.active
            && hungry(world) == 0
            && away.length() < 1.5
        {
            let mut push = away.unit();
            let mut nearest = 1000.0;
            for jellyfish in &world.jelly {
                if jellyfish.behaviour.state == JellyState::Hungry
                    && (jellyfish.motion.pos - fish.motion.pos).length() < nearest
                {
                    nearest = (jellyfish.motion.pos - fish.motion.pos).length();
                    push = (fish.motion.pos - jellyfish.motion.pos).unit();
                }
            }
            desired_velocity = desired_velocity + push * 2.5;
        }
        let mut danger = 1000.0_f32;
        for jellyfish in &world.jelly {
            if matches!(
                jellyfish.behaviour.state,
                JellyState::Hungry | JellyState::Arriving | JellyState::Leaving
            ) {
                danger = danger.min((fish.motion.pos - jellyfish.motion.pos).length())
            }
        }
        fish.rescue.song_escort = if hearing {
            fish.rescue.song_escort + dt
        } else {
            fish.rescue.song_risk_cycle = -1;
            0.0
        };
        if hearing
            && threat_distance(world, fish.motion.pos) < 4.0
            && world.session.water == Water::Visit
        {
            fish.rescue.song_risk_cycle = world.session.cycle
        }
        if hearing
            && danger >= 6.0
            && fish.rescue.song_escort >= 1.0
            && world.session.water == Water::Visit
            && fish.rescue.song_risk_cycle == world.session.cycle
            && fish.rescue.song_rescued_cycle != world.session.cycle
        {
            fish.rescue.song_rescued_cycle = world.session.cycle;
            world.fish[i] = fish;
            award_rescue(world, i);
            fish = world.fish[i];
        }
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
        world.fish[i] = fish;
    }
}
