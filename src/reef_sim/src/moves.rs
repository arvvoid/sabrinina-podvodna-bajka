// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Deliberate swim gestures. Inputs are press edges, never pointer steering.
use crate::*;

const DOUBLE_TAP: f32 = 0.30;
const DASH_TIME: f32 = 0.48;
const SPIN_TIME: f32 = 0.82;
const PASSAGE_TIME: f32 = 1.65;
// Match the opening used by the reading-screen swim and the opposite ruins.
const ARCH: V2 = v(-11.5, 7.0);
const RUINS: V2 = v(13.5, 10.5);
const EXIT: V2 = v(10.0, 9.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SwimMove {
    #[default]
    Free,
    Dash(V2),
    Pirouette,
    Passage {
        start: V2,
        pitch: f32,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Maneuver {
    pub kind: SwimMove,
    pub progress: f32,
    cooldown: f32,
    last_tap: V2,
    tap_window: f32,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Maneuver {
    pub fn passing(self) -> bool {
        matches!(self.kind, SwimMove::Passage { .. })
    }

    pub fn spin(self) -> f32 {
        if self.kind == SwimMove::Pirouette {
            std::f32::consts::TAU * ease(self.progress)
        } else {
            0.0
        }
    }

    pub fn depth_fraction(self) -> f32 {
        if self.passing() {
            ease(2.0 * self.progress.min(1.0 - self.progress))
        } else {
            0.0
        }
    }

    pub fn boost(self) -> V2 {
        let (direction, speed) = match self.kind {
            SwimMove::Dash(direction) => (direction, 16.0),
            SwimMove::Pirouette => (v(0.0, 1.0), 9.5),
            _ => return V2::default(),
        };
        direction * (speed * (self.progress * std::f32::consts::PI).sin().powi(2))
    }
}

pub fn arch_available(world: &World) -> bool {
    let s = &world.sabrina;
    (s.motion.pos - ARCH).length() <= 3.2
        && s.maneuver.kind == SwimMove::Free
        && s.maneuver.cooldown == 0.0
        && s.vitality.stunned <= 0.0
        && !s.wave.charging
        && !s.wave.active
        && s.throw_time < 0.0
        && world.crystal.magic.state == Spell::Resting
        && !s.song.active
        && s.song.strength <= 0.0
}

pub(crate) fn advance(world: &mut World, dt: f32, input: &mut Input) {
    let can_enter = input.arch && arch_available(world);
    let s = &mut world.sabrina;
    let m = &mut s.maneuver;
    m.cooldown = (m.cooldown - dt).max(0.0);
    m.tap_window = (m.tap_window - dt).max(0.0);
    if s.vitality.stunned > 0.0 {
        m.kind = SwimMove::Free;
        m.tap_window = 0.0;
    } else if m.cooldown == 0.0
        && m.kind == SwimMove::Free
        && !s.wave.charging
        && !s.wave.active
        && s.throw_time < 0.0
        && !input.cast
        && !input.wave
        && !input.toggle_song
    {
        if can_enter {
            m.kind = SwimMove::Passage {
                start: s.motion.pos,
                pitch: s.swimming.pitch,
            };
        } else if input.tap != V2::default() && !input.arch {
            if m.tap_window > 0.0 && m.last_tap == input.tap {
                m.kind = if input.tap.y > 0.0 && !world.settings.reduced_motion {
                    SwimMove::Pirouette
                } else {
                    SwimMove::Dash(input.tap.unit())
                };
            } else {
                m.last_tap = input.tap;
                m.tap_window = DOUBLE_TAP;
            }
        }
        if m.kind != SwimMove::Free {
            m.tap_window = 0.0;
            m.progress = 0.0;
        }
    }
    let duration = match m.kind {
        SwimMove::Free => return,
        SwimMove::Dash(_) => DASH_TIME,
        SwimMove::Pirouette => SPIN_TIME,
        SwimMove::Passage { .. } => {
            *input = Input::default();
            PASSAGE_TIME
        }
    };
    m.progress = (m.progress + dt / duration).min(1.0);
    if m.progress >= 1.0 {
        if m.passing() {
            s.motion.pos = EXIT;
            s.motion.velocity = v(-3.0, 0.0);
        }
        m.cooldown = if m.passing() { 3.0 } else { 0.45 };
        m.kind = SwimMove::Free;
    }
}

pub(crate) fn passage(s: &mut SabrinaEntity) -> bool {
    let SwimMove::Passage { start, pitch } = s.maneuver.kind else {
        return false;
    };
    let t = s.maneuver.progress;
    // Switch sides only while fully behind the reef. Keep the two paths
    // separate so no collision or velocity crosses the middle of the stage.
    if t < 0.5 {
        let u = ease(t * 2.0);
        s.motion.pos = start + (ARCH - start) * u;
        s.swimming.pitch = pitch + (-0.22 - pitch) * u;
    } else {
        let u = ease(t * 2.0 - 1.0);
        s.motion.pos = RUINS + (EXIT - RUINS) * u;
        s.swimming.facing = -1.0;
        s.swimming.yaw = -std::f32::consts::PI;
        s.swimming.pitch = -0.22 + 0.22 * u;
    }
    s.motion.velocity = v(0.0, 0.0);
    true
}
