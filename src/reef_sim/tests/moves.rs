// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
use reef_sim::{
    moves::{SwimMove, Trick},
    *,
};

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
        trick: Some(Trick::Arch),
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
    for _ in 0..(passage::DURATION / DT) as usize + 8 {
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
        let s = &shown.sabrina;
        let depth = passage::depth(s);
        assert!(depth > -24.0 && passage::scale(s) > 0.35);
        assert!((s.motion.pos - previous.sabrina.motion.pos).length() < 0.3);
        assert!((depth - passage::depth(&previous.sabrina)).abs() < 0.5);
        // The entire orbit shrinks with Sabrina as she recedes behind the rocks.
        let planar = (shown.crystal.motion.pos - s.motion.pos).length();
        let distance = planar.hypot(shown.crystal.magic.depth - depth);
        assert!((1.78..2.0).contains(&(distance / passage::scale(s))));
        if s.motion.pos.x.abs() < 8. {
            assert!(depth < -20.);
            crossed |= s.motion.pos.x.abs() < 0.15;
        }
        assert_eq!(world.crystal.magic.state, Spell::Resting);
        assert!(!world.sabrina.song.active && !world.sabrina.wave.active);
    }
    assert!(crossed);
    assert!(!world.sabrina.maneuver.passing());
    assert!((world.sabrina.motion.pos - v(10., 9.)).length() < 0.5);
}

#[test]
fn acrobatics_turn_once_then_release_control() {
    for trick in [Trick::Backflip, Trick::RollLeft, Trick::RollRight] {
        let mut world = World::default();
        world.sabrina.motion.pos = v(0., 8.);
        let start = world.sabrina.motion.pos;
        let mut peak = 0.0_f32;
        for i in 0..80 {
            step(
                &mut world,
                DT,
                Input {
                    trick: (i == 0).then_some(trick),
                    ..Input::default()
                },
            );
            let m = world.sabrina.maneuver;
            let turn = match trick {
                Trick::Backflip => m.flip(),
                Trick::RollLeft => -m.roll(),
                _ => m.roll(),
            };
            assert!((0.0..=std::f32::consts::TAU).contains(&turn));
            peak = peak.max(turn);
            for part in sabrina_body(&world.sabrina) {
                assert!(part.a.length().is_finite() && part.b.length().is_finite());
            }
        }
        assert!(peak > 6.25);
        assert_eq!(world.sabrina.maneuver.kind, SwimMove::Free);
        let travel = world.sabrina.motion.pos - start;
        match trick {
            Trick::Backflip => assert!(travel.y > 1.0),
            Trick::RollLeft => assert!(travel.x < -3.0),
            _ => assert!(travel.x > 3.0),
        }
        world.settings.reduced_motion = true;
        coast(&mut world, 60);
        step(
            &mut world,
            DT,
            Input {
                trick: Some(trick),
                ..Input::default()
            },
        );
        assert!(matches!(world.sabrina.maneuver.kind, SwimMove::Dash(_)));
    }
}

#[test]
fn sweep_gently_pushes_a_group_behind_the_tail_once() {
    for facing in [1.0, -1.0] {
        let mut world = World::default();
        world.sabrina.motion.pos = v(0., 10.);
        world.sabrina.swimming.facing = facing;
        world.sabrina.swimming.yaw = if facing < 0.0 {
            -std::f32::consts::PI
        } else {
            0.0
        };
        step(
            &mut world,
            DT,
            Input {
                trick: Some(Trick::Sweep),
                ..Input::default()
            },
        );
        while world.sabrina.maneuver.progress + DT / 0.72 < 0.55 {
            coast(&mut world, 1);
        }
        let base = sabrina_body(&world.sabrina)[7].b;
        let behind = (base - world.sabrina.motion.pos).unit();
        let side = v(-behind.y, behind.x);
        for (i, offset) in [
            behind * 1.6,
            behind * 1.3 + side * 1.4,
            behind * 1.3 - side * 1.4,
            behind * 5.,
            behind * (-5.),
        ]
        .into_iter()
        .enumerate()
        {
            let fish = &mut world.fish[i];
            fish.life.active = true;
            fish.motion.pos = base + offset;
            fish.motion.direction = behind;
        }
        coast(&mut world, 1);
        for fish in &world.fish[..3] {
            let speed = fish.contact.impulse.dot(behind);
            assert!(speed > 0.3 && speed < 3.5, "{speed}");
            assert_eq!(fish.rescue.wave_flow, 0.);
        }
        assert_eq!(world.fish[3].contact.impulse, V2::default());
        assert_eq!(world.fish[4].contact.impulse, V2::default());
        let impulse = world.fish[0].contact.impulse.length();
        coast(&mut world, 1);
        assert!(world.fish[0].contact.impulse.length() < impulse);
        assert_eq!(world.points.score, 0);
        assert_eq!(world.sabrina.wave.cooldown, 0.);
    }
}

#[test]
fn passage_turns_smoothly_from_both_sides_of_the_opening() {
    for facing in [-1.0, 1.0] {
        for start in [v(-14.6, 7.), v(-8.4, 7.), v(-11.5, 4.), v(-11.5, 10.)] {
            let mut world = World::default();
            let s = &mut world.sabrina;
            s.motion.pos = start;
            s.swimming.facing = facing;
            s.swimming.yaw = if facing < 0.0 {
                -std::f32::consts::PI
            } else {
                0.0
            };
            let mut previous = sabrina_visual_yaw(s);
            for frame in 0..(passage::DURATION / DT) as usize + 2 {
                step(
                    &mut world,
                    DT,
                    Input {
                        trick: (frame == 0).then_some(Trick::Arch),
                        ..Input::default()
                    },
                );
                let s = &world.sabrina;
                let yaw = sabrina_visual_yaw(s);
                let delta = yaw - previous;
                assert!(
                    delta.sin().atan2(delta.cos()).abs() < 0.16,
                    "{frame}: {delta}"
                );
                previous = yaw;
            }
            assert!((world.sabrina.motion.pos - passage::EXIT).length() < 0.3);
        }
    }
}
