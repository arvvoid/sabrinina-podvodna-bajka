// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
use reef_sim::{moves::SwimMove, *};

const DT: f32 = 1.0 / 60.0;

fn tap(world: &mut World, direction: V2) {
    step(
        world,
        DT,
        Input {
            tap: direction,
            movement: direction,
            ..Input::default()
        },
    );
}

fn coast(world: &mut World, frames: usize) {
    for _ in 0..frames {
        step(world, DT, Input::default());
    }
}

#[test]
fn dashes_need_two_fresh_presses_and_recover() {
    for direction in [v(1., 0.), v(-1., 0.), v(0., -1.)] {
        let mut world = World::default();
        world.sabrina.motion.pos = v(0., 10.);
        tap(&mut world, direction);
        coast(&mut world, 20);
        tap(&mut world, direction);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
        coast(&mut world, 5);
        let start = world.sabrina.motion.pos;
        tap(&mut world, direction);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Dash(direction));
        coast(&mut world, 31);
        assert!((world.sabrina.motion.pos - start).dot(direction) > 3.);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
        tap(&mut world, direction);
        tap(&mut world, direction);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
    }
}

#[test]
fn holding_up_keeps_posture_forward_without_spinning() {
    let mut world = World::default();
    let up = v(0., 1.);
    tap(&mut world, up);
    for _ in 0..120 {
        step(
            &mut world,
            DT,
            Input {
                movement: up,
                ..Input::default()
            },
        );
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
        assert!(world.sabrina.swimming.pitch <= 0.67);
    }
}

#[test]
fn rising_turn_opens_arms_and_respects_reduced_motion() {
    let up = v(0., 1.);
    for reduced in [false, true] {
        let mut world = World::default();
        world.settings.reduced_motion = reduced;
        tap(&mut world, up);
        coast(&mut world, 6);
        tap(&mut world, up);
        coast(&mut world, 23);
        let s = &world.sabrina;
        if reduced {
            assert_eq!(s.maneuver.kind, SwimMove::Dash(up));
            assert_eq!(s.maneuver.spin(), 0.);
        } else {
            assert_eq!(s.maneuver.kind, SwimMove::Pirouette);
            assert!((s.maneuver.spin() - std::f32::consts::PI).abs() < 0.2);
            assert!(arm_rotation(s, true).1 > 0.5 && arm_rotation(s, false).1 < -0.5);
        }
        coast(&mut world, 36);
        assert!(world.sabrina.motion.pos.y > 9.);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
    }
}

#[test]
fn arch_requires_proximity_and_never_sweeps_across_the_foreground() {
    let mut world = World::default();
    let enter = Input {
        arch: true,
        ..Input::default()
    };
    step(&mut world, DT, enter);
    assert!(!world.sabrina.maneuver.passing());
    world.sabrina.motion.pos = v(-10., 7.);
    world.sabrina.wave.charging = true;
    assert!(!moves::arch_available(&world));
    world.sabrina.wave.charging = false;
    assert!(moves::arch_available(&world));
    step(&mut world, DT, enter);
    assert!(world.sabrina.maneuver.passing());
    let mut crossed = false;
    for _ in 0..110 {
        let previous = world.clone();
        let during = world.sabrina.maneuver.passing();
        step(
            &mut world,
            DT,
            Input {
                cast: during,
                wave: during,
                toggle_song: during,
                ..Input::default()
            },
        );
        let shown = presentation::interpolate(&previous, &world, 0.5);
        assert!(shown.sabrina.motion.pos.x.abs() > 8.);
        assert!(shown.crystal.motion.pos.x.abs() > 7.);
        if previous.sabrina.motion.pos.x < 0. && world.sabrina.motion.pos.x > 0. {
            crossed = true;
            assert!(shown.sabrina.maneuver.depth_fraction() > 0.99);
        }
        assert_eq!(world.crystal.magic.state, Spell::Resting);
        assert!(!world.sabrina.song.active && !world.sabrina.wave.active);
    }
    assert!(crossed);
    assert!(!world.sabrina.maneuver.passing());
    assert!((world.sabrina.motion.pos - v(10., 9.)).length() < 0.5);
}
