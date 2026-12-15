// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
use reef_sim::*;

fn world() -> World {
    let mut world = World::default();
    reset(&mut world, 27, Settings::default());
    world
}

fn advance(world: &mut World, n: usize) {
    for _ in 0..n {
        step(world, 1.0 / 60.0, Input::default());
    }
}

#[test]
fn generation_handles_reject_reused_slots() {
    let mut world = world();
    let old = world.fish[0].id;
    assert!(find_fish(&world, old).is_some());
    world.fish[0].life.active = false;
    assert_eq!(add_fish(&mut world, 1, false), 1);
    assert!(find_fish(&world, old).is_none());
    let current = world.fish[0].id;
    reset(&mut world, 27, Settings::default());
    assert!(find_fish(&world, current).is_none());
    assert!(find_jelly(&world, current).is_none());
}

#[test]
fn population_waits_until_last_visitor_disappears() {
    for state in [
        JellyState::Arriving,
        JellyState::Hungry,
        JellyState::Leaving,
    ] {
        for empty in [true, false] {
            let mut world = world();
            if empty {
                for fish in &mut world.fish {
                    fish.life.active = false;
                }
            }
            world.jelly[2].behaviour.state = state;
            world.jelly[2].motion.pos = v(12.0, 12.0);
            world.session.spawn_in = 0.0;
            let count = alive(&world);
            let mut events = Events::default();
            encounters::population_and_visits(&mut world, 1.0 / 60.0, &mut events);
            assert_eq!(alive(&world), count);
            assert_eq!(world.session.spawn_in, 0.0);
            assert_eq!(events.spawned, 0);
            world.jelly[2].behaviour.state = JellyState::Hidden;
            encounters::population_and_visits(&mut world, 1.0 / 60.0, &mut events);
            assert!(alive(&world) > count);
        }
    }
}

#[test]
fn song_exhaustion_requires_a_complete_recharge() {
    let mut world = world();
    assert!(toggle_song(&mut world));
    let initial = song_radius(&world);
    advance(&mut world, 60);
    assert!(song_radius(&world) > initial);
    advance(&mut world, 720);
    assert!(world.sabrina.song.locked);
    assert!(!toggle_song(&mut world));
    advance(&mut world, 1201);
    assert_eq!(world.sabrina.song.energy, 100.0);
    assert!(!world.sabrina.song.locked);
    assert!(toggle_song(&mut world));
}

#[test]
fn voluntary_song_stop_can_restart_before_full() {
    let mut world = world();
    toggle_song(&mut world);
    advance(&mut world, 60);
    toggle_song(&mut world);
    assert!(!world.sabrina.song.locked);
    assert!(toggle_song(&mut world));
}

fn swimming_pair() -> World {
    let mut world = World::default();
    world.settings.aquarium = true;
    world.sabrina.motion.pos = v(-4.0, 9.0);
    for fish in &mut world.fish[..2] {
        fish.life.active = true;
        fish.appearance.birth = 1.0;
        fish.motion.pos = v(0.0, 9.0);
        fish.swimming.turn_in = 10.0;
    }
    world
}

fn song_pair() -> World {
    let mut world = swimming_pair();
    world.sabrina.song.active = true;
    world.sabrina.song.strength = 1.0;
    for fish in &mut world.fish[..2] {
        fish.rescue.song_escort = 1.0;
    }
    world
}

#[test]
fn only_fish_together_in_the_active_song_make_space_for_each_other() {
    let mut world = song_pair();
    let mut silent = world.clone();
    silent.sabrina.song.active = false;
    let mut faded = world.clone();
    faded.sabrina.song.strength = 0.05;
    let mut outside = world.clone();
    outside.sabrina.song.energy = 1.0;
    let mut edge = world.clone();
    edge.fish[0].motion.pos.x = song_radius(&edge) - 4.1;
    edge.fish[1].motion.pos.x = song_radius(&edge) - 4.0;
    let mut swept = world.clone();
    swept.fish[0].rescue.wave_flow = 0.2;
    let mut teleport = world.clone();
    teleport.fish[1].rescue.teleport = 0.1;
    for mut free in [silent, faded, outside, edge, swept, teleport] {
        let start = free.fish;
        soft_contacts(&mut free);
        for (f, s) in free.fish[..2].iter().zip(start) {
            assert_eq!(f.motion.pos, s.motion.pos);
        }
    }

    soft_contacts(&mut world);
    assert!(contact_gap(fish_body(&world.fish[0]), fish_body(&world.fish[1])) >= 0.0);
    for fish in &world.fish[..2] {
        assert_eq!(fish.contact.impulse, V2::default());
        assert_eq!(fish.motion.velocity, V2::default());
    }
    assert_eq!(world.points.score, 0);
    assert_eq!(world.sabrina.vitality.health, 100.0);
}

#[test]
fn song_eases_apart_mid_crossing_fish_without_an_entry_jump() {
    let mut world = song_pair();
    let dt = 1.0 / 60.0;
    for tick in 1..=24 {
        let start = world.fish;
        world.fish[0].rescue.song_escort = tick as f32 * dt;
        soft_contacts(&mut world);
        for (fish, old) in world.fish[..2].iter().zip(start) {
            assert!((fish.motion.pos - old.motion.pos).length() < 0.05);
        }
    }
    assert!(contact_gap(fish_body(&world.fish[0]), fish_body(&world.fish[1])) >= 0.0);
}

#[test]
fn seeded_school_swims_up_and_down_on_independent_curves() {
    let mut school = world();
    school.settings.aquarium = true;
    let mut replay = school.clone();
    let mut climbed = [false; FISH_COUNT];
    let mut dived = [false; FISH_COUNT];
    let mut opposing = 0;
    let dt = 1.0 / 60.0;
    for _ in 0..12 * 60 {
        let previous = school.fish;
        step_reading(&mut school, dt, v(0.0, 0.0));
        step_reading(&mut replay, dt, v(0.0, 0.0));
        let mut rising = false;
        let mut falling = false;
        for (i, fish) in school.fish.iter().enumerate() {
            if !fish.life.active {
                continue;
            }
            let m = fish.motion;
            assert_eq!(m.pos, replay.fish[i].motion.pos);
            assert_eq!(m.pos, bounds(m.pos));
            assert!((m.direction - previous[i].motion.direction).length() <= 1.36 * dt);
            assert!((m.pos - previous[i].motion.pos).length() < 0.1);
            climbed[i] |= m.direction.y > 0.7;
            dived[i] |= m.direction.y < -0.7;
            rising |= m.direction.y > 0.7;
            falling |= m.direction.y < -0.7;
        }
        if rising && falling {
            opposing += 1;
        }
    }
    // Most fish sample both steep slopes, and they don't all crest together.
    let both = (0..FISH_COUNT).filter(|&i| climbed[i] && dived[i]).count();
    assert!(both * 2 > alive(&school) as usize);
    assert!(opposing > 6 * 60);
}

#[test]
fn glancing_dives_in_the_song_clear_sideways_without_a_vertical_jump() {
    let mut world = song_pair();
    for (i, fish) in world.fish[..2].iter_mut().enumerate() {
        fish.motion.pos = v(0.85 * i as f32, 9.0);
        fish.motion.direction = v(0.0, if i == 0 { 1.0 } else { -1.0 });
    }
    soft_contacts(&mut world);
    assert!(contact_gap(fish_body(&world.fish[0]), fish_body(&world.fish[1])) >= 0.0);
    for (i, fish) in world.fish[..2].iter().enumerate() {
        assert!((fish.motion.pos - v(0.85 * i as f32, 9.0)).length() < 0.01);
    }
}

#[test]
fn fish_cross_as_if_swimming_alone_in_gameplay_and_reading_scenes() {
    use std::f32::consts::{FRAC_PI_2, PI};
    for dt in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 120.0] {
        for reading in [false, true] {
            for angle in [PI, FRAC_PI_2, 0.0] {
                let mut pair = swimming_pair();
                pair.sabrina.motion.pos = v(-12.0, 5.0);
                // Head-on, crossing and overtaking, all of the same species.
                let fast = &mut pair.fish[0];
                fast.motion.pos = v(-1.0, 9.0);
                fast.swimming.base_step = 3.0;
                fast.swimming.speed = 2.2;
                fast.motion.velocity = fast.motion.direction * fast.swimming.speed;
                let slow = &mut pair.fish[1];
                slow.motion.direction = v(angle.cos(), angle.sin());
                slow.motion.pos = v(0.0, 9.0) - slow.motion.direction * 0.5;
                slow.swimming.cruise_heading = angle;
                slow.swimming.base_step = 1.0;
                slow.swimming.speed = 1.1;
                slow.motion.velocity = slow.motion.direction * slow.swimming.speed;

                let mut alone = [pair.clone(), pair.clone()];
                alone[0].fish[1].life.active = false;
                alone[1].fish[0].life.active = false;
                let tick = |world: &mut World| {
                    if reading {
                        step_reading(world, dt, V2::default());
                    } else {
                        fish::fish_swimming(world, dt);
                        soft_contacts(world);
                    }
                };
                let mut crossed = false;
                for _ in 0..(2.0 / dt) as usize {
                    tick(&mut pair);
                    crossed |=
                        contact_gap(fish_body(&pair.fish[0]), fish_body(&pair.fish[1])) < 0.0;
                    for (i, solo) in alone.iter_mut().enumerate() {
                        tick(solo);
                        assert_eq!(pair.fish[i].motion.pos, solo.fish[i].motion.pos);
                        assert_eq!(pair.fish[i].motion.velocity, solo.fish[i].motion.velocity);
                        assert_eq!(pair.fish[i].contact.impulse, V2::default());
                    }
                }
                assert!(crossed);
                assert!(pair.fish[0].motion.pos.x > pair.fish[1].motion.pos.x);
            }
        }
    }
}

#[test]
fn wave_pushes_fish_and_damages_close_jellyfish_once() {
    let mut world = world();
    world.sabrina.motion.pos = v(0.0, 8.0);
    for fish in &mut world.fish {
        fish.life.active = false;
    }
    world.fish[0].life.active = true;
    world.fish[0].motion.pos = v(2.0, 8.5);
    world.jelly[0].behaviour.state = JellyState::Hungry;
    world.jelly[0].motion.pos = v(1.5, 8.5);
    let mut events = Events::default();
    magic::water_wave(
        &mut world,
        0.016,
        Input {
            wave: true,
            ..Input::default()
        },
        &mut events,
    );
    assert!(events.wave_cast);
    for _ in 0..25 {
        magic::water_wave(&mut world, 0.016, Input::default(), &mut events);
    }
    assert!(world.fish[0].contact.impulse.x > 4.0);
    assert_eq!(world.jelly[0].behaviour.health, 90.0);
    assert!(world.jelly[0].behaviour.knockback.x > 0.0);
    let cast = world.sabrina.wave.cast_id;
    magic::water_wave(
        &mut world,
        0.016,
        Input {
            wave: true,
            ..Input::default()
        },
        &mut events,
    );
    assert_eq!(world.sabrina.wave.cast_id, cast);
}

#[test]
fn all_contacting_fish_are_eaten_and_grow_the_visitor() {
    let mut world = world();
    world.sabrina.motion.pos = v(-12.0, 14.0);
    for fish in &mut world.fish {
        fish.life.active = false;
    }
    let jellyfish = &mut world.jelly[0];
    jellyfish.behaviour.state = JellyState::Hungry;
    jellyfish.motion.pos = v(0.0, 8.0);
    jellyfish.behaviour.turn_in = 10.0;
    let before = jelly_scale(jellyfish);
    for i in 0..3 {
        world.fish[i].life.active = true;
        world.fish[i].motion.pos = v(i as f32 * 0.1, 8.0);
    }
    let mut events = Events::default();
    jellyfish::jellyfish_and_contacts(&mut world, 0.0, &mut events);
    assert_eq!(events.eaten, 3);
    assert_eq!(world.jelly[0].behaviour.eaten, 3);
    assert!(jelly_scale(&world.jelly[0]) > before);
    assert!(
        world.fish[..3]
            .iter()
            .all(|fish| !fish.life.active && fish.life.pop_time > 0.0)
    );
}

#[test]
fn sting_stuns_and_terminal_state_is_frozen() {
    let mut world = world();
    for fish in &mut world.fish {
        fish.life.active = false;
    }
    world.sabrina.vitality.health = 20.0;
    world.jelly[0].motion.pos = world.sabrina.motion.pos;
    world.jelly[0].behaviour.state = JellyState::Hungry;
    let events = step(&mut world, 1.0 / 60.0, Input::default());
    assert!(events.hit && events.game_over);
    assert_eq!(world.sabrina.vitality.health, 0.0);
    let pos = world.sabrina.motion.pos;
    let t = world.session.time;
    advance(&mut world, 200);
    assert_eq!(world.session.time, t);
    assert_eq!(world.sabrina.motion.pos, pos);
}

#[test]
fn resting_crystal_circles_clear_of_the_back_and_trail_follows_the_same_path() {
    let mut world = world();
    for yaw in [0.0, -1.5, -std::f32::consts::PI] {
        for pitch in [-1.1, 0.0, 0.65] {
            world.sabrina.swimming.yaw = yaw;
            world.sabrina.swimming.pitch = pitch;
            let heading = sabrina_visual_yaw(&world.sabrina);
            let axis = pitch + 35.0_f32.to_radians();
            for frame in 0..420 {
                world.session.time = frame as f32 / 60.0;
                let point = crystal_orbit(&world, 0.0);
                let depth = point.depth - passage::depth(&world.sabrina);
                // Undo the view rotation to measure the radius around her torso.
                let side = v(point.offset.x, depth).rotate(heading);
                let torso = v(side.x, point.offset.y).rotate(-axis);
                assert!((0.62..0.88).contains(&torso.x));
                assert!((1.74..1.78).contains(&torso.y.hypot(side.y)));
                world.session.time += 0.05;
                let trail = crystal_orbit(&world, 0.05);
                assert!((point.offset - trail.offset).length() < 0.00001);
                assert!((point.depth - trail.depth).abs() < 0.00001);
            }
        }
    }
}

#[test]
fn crystal_gathers_to_palm_before_release_at_every_heading() {
    for yaw in [0.0, -1.5, -std::f32::consts::PI] {
        for pitch in [-1.1, 0.0, 1.1] {
            let mut world = world();
            world.sabrina.swimming.yaw = yaw;
            world.sabrina.swimming.pitch = pitch;
            let mut events = Events::default();
            magic::crystal(
                &mut world,
                0.5,
                Input {
                    cast: true,
                    ..Input::default()
                },
                &mut events,
            );
            assert_eq!(world.crystal.magic.state, Spell::Charging);
            let palm = sabrina_palm(&world.sabrina);
            assert!((palm.offset - world.crystal.motion.pos).length() < 0.0001);
            assert!((palm.depth - world.crystal.magic.depth).abs() < 0.0001);
            assert_eq!(world.sabrina.cooldown, 0.0);
            magic::crystal(&mut world, 0.61, Input::default(), &mut events);
            assert_eq!(world.crystal.magic.state, Spell::Flying);
            assert!(events.launch);
            assert_eq!(world.sabrina.cooldown, 12.0);
        }
    }
}

#[test]
fn time_step_is_capped_and_nonpositive_steps_do_nothing() {
    let mut a = world();
    let mut b = a.clone();
    step(&mut a, 1.0, Input::default());
    step(&mut b, 1.0 / 30.0, Input::default());
    assert_eq!(a.sabrina.motion.pos, b.sabrina.motion.pos);
    assert_eq!(a.session.time, b.session.time);
    let t = a.session.time;
    step(&mut a, -1.0, Input::default());
    assert_eq!(a.session.time, t);
}

#[test]
fn seeded_rng_matches_mt19937_reference() {
    let mut r = world::Rng::new(5489);
    assert_eq!(r.next_u32(), 3499211612);
    assert_eq!(r.next_u32(), 581869302);
    assert_eq!(r.next_u32(), 3890346734);
}
