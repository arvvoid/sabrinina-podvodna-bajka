// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Deliberate swim gestures. Inputs are press edges, never pointer steering.
use crate::*;

const DOUBLE_TAP: f32 = 0.30;
const DASH_TIME: f32 = 0.48;
const SPIN_TIME: f32 = 0.82;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trick {
    Arch,
    Sweep,
    RollLeft,
    RollRight,
    Backflip,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SwimMove {
    #[default]
    Free,
    Dash(V2),
    Pirouette,
    TailSweep,
    Corkscrew(f32),
    Backflip,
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

    pub fn flip(self) -> f32 {
        if self.kind == SwimMove::Backflip {
            std::f32::consts::TAU * ease(self.progress)
        } else {
            0.0
        }
    }

    pub fn roll(self) -> f32 {
        if let SwimMove::Corkscrew(side) = self.kind {
            side * std::f32::consts::TAU * ease(self.progress)
        } else {
            0.0
        }
    }

    // Additive pitch on the first two tail joints. The second follows the
    // first so the flukes whip through just after the waist changes direction.
    pub fn tail_bend(self, joint: usize) -> f32 {
        let delay = joint as f32 * 0.08;
        let t = ((self.progress - delay) / (1.0 - delay)).clamp(0.0, 1.0);
        let envelope = (std::f32::consts::PI * t).sin().powi(2);
        match self.kind {
            SwimMove::TailSweep => 0.42 * envelope * (std::f32::consts::TAU * t).sin(),
            SwimMove::Backflip => -0.43 * envelope,
            _ => 0.0,
        }
    }

    pub fn boost(self) -> V2 {
        let (direction, speed) = match self.kind {
            SwimMove::Dash(direction) => (direction, 16.0),
            SwimMove::Pirouette => (v(0.0, 1.0), 9.5),
            SwimMove::Corkscrew(side) => (v(side, 0.0), 8.0),
            SwimMove::Backflip => (v(0.0, 1.0), 3.5),
            _ => return V2::default(),
        };
        direction * (speed * (self.progress * std::f32::consts::PI).sin().powi(2))
    }
}

pub fn arch_available(world: &World) -> bool {
    let s = &world.sabrina;
    (s.motion.pos - passage::ARCH).length() <= 3.2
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
    let can_enter = input.trick == Some(Trick::Arch) && arch_available(world);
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
        if let Some(trick) = input.trick {
            m.tap_window = 0.0;
            m.kind = match trick {
                Trick::Arch if can_enter => SwimMove::Passage {
                    start: s.motion.pos,
                    pitch: s.swimming.pitch,
                },
                Trick::Arch => SwimMove::Free,
                Trick::Sweep => SwimMove::TailSweep,
                Trick::Backflip if world.settings.reduced_motion => SwimMove::Dash(v(0.0, 1.0)),
                Trick::Backflip => SwimMove::Backflip,
                Trick::RollLeft | Trick::RollRight => {
                    let side = if trick == Trick::RollLeft { -1.0 } else { 1.0 };
                    s.swimming.facing = side;
                    if world.settings.reduced_motion {
                        SwimMove::Dash(v(side, 0.0))
                    } else {
                        SwimMove::Corkscrew(side)
                    }
                }
            };
        } else if input.tap != V2::default() {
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
        SwimMove::TailSweep => {
            input.movement = V2::default();
            0.72
        }
        SwimMove::Backflip => 1.05,
        SwimMove::Corkscrew(_) => 0.96,
        SwimMove::Passage { .. } => {
            *input = Input::default();
            passage::DURATION
        }
    };
    let before = m.progress;
    m.progress = (m.progress + dt / duration).min(1.0);
    if m.progress >= 1.0 {
        if m.passing() {
            s.motion.pos = passage::EXIT;
            s.motion.velocity = v(-3.0, 0.0);
        }
        m.cooldown = if m.passing() { 3.0 } else { 0.45 };
        m.kind = SwimMove::Free;
    }
    if m.kind == SwimMove::TailSweep && before < 0.55 && m.progress >= 0.55 {
        sweep_fish(s, &mut world.fish);
    }
}

// One pulse per stroke. Use the actual fluke base, including pitch and turns.
// This is ordinary water contact, with no wave damage, score or rescue flags.
fn sweep_fish(s: &SabrinaEntity, school: &mut [FishEntity]) {
    let base = sabrina_body(s)[7].b;
    let behind = (base - s.motion.pos).unit();
    const REACH: f32 = 3.2;
    for fish in school {
        if !fish.life.active || fish.rescue.teleport > 0.0 {
            continue;
        }
        let offset = fish.motion.pos - base;
        let distance = offset.length();
        if distance >= REACH || offset.dot(behind) < -0.7 {
            continue;
        }
        let direction = (behind + offset.unit() * 0.65).unit();
        let speed = 3.4 * (1.0 - ease(distance / REACH));
        contacts::impulse(fish, direction * speed, direction);
    }
}
