// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Root-pinned, damped hair chains with stylized currents and inertial follow-through.
use crate::{
    assets::{Actor, CharacterSurface},
    presentation::Presentation,
    settings::Preferences,
};
use bevy::{
    app::AnimationSystems,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    transform::TransformSystems,
};

pub(crate) const HAIR_CHAINS: usize = 5;
pub(crate) const HAIR_SEGMENTS: usize = 5;

/// These four joints share their rest axes, so their local rotations
/// describe the back and the gaze independently of the swimmer's heading.
#[derive(Component)]
pub(crate) struct HairGuide;

fn rest_pitch(lane: usize, segment: usize, idle: f32) -> f32 {
    // Roll over the shoulders, drape along the back, then curl out at the tips.
    let shoulder = lane.abs_diff(HAIR_CHAINS / 2) as f32 * 0.125;
    let swimming: [f32; HAIR_SEGMENTS] = [-0.27 - shoulder, 0.245 + shoulder, 0.17, -0.135, -0.095];
    let settled = [-0.19 - shoulder, 0.198 + shoulder, 0.14, -0.11, -0.095];
    swimming[segment - 1].lerp(settled[segment - 1], idle)
}

fn clearance(back_pitch: f32, inward_bend: f32, idle: f32) -> f32 {
    // Only lift a lock when its free swing would carry it into the back.
    // The lower bound keeps the ends off the waist during deep dives.
    let swimming = (0.56 * back_pitch - 0.008).max(-0.112);
    let settled = (0.6 * back_pitch - 0.012).max(-0.045);
    let minimum = swimming.lerp(settled, idle);
    // Ease into contact so a curl doesn't stop abruptly against the back.
    let bend = minimum + inward_bend;
    let margin = 0.025;
    if bend.abs() < margin {
        (bend + margin).powi(2) / (4.0 * margin)
    } else {
        bend.max(0.0)
    }
}

#[derive(Component)]
pub(crate) struct HairBone {
    lane: usize,
    segment: usize,
    rest: Quat,
    pitch_axis: Vec3,
    yaw_axis: Vec3,
    spring: Spring,
}

impl HairBone {
    pub(crate) fn new(name: &str, rest: Quat, model_rotation: Quat) -> Option<Self> {
        let (lane, segment) = name.strip_prefix("Hair_")?.split_once('_')?;
        let lane: usize = lane.parse().ok()?;
        let segment: usize = segment.parse().ok()?;
        if lane >= HAIR_CHAINS || !(1..=HAIR_SEGMENTS).contains(&segment) {
            return None;
        }
        Some(Self {
            lane,
            segment,
            rest,
            pitch_axis: model_rotation.inverse() * Vec3::Z,
            yaw_axis: model_rotation.inverse() * Vec3::Y,
            spring: Spring::default(),
        })
    }

    fn rotation(&self, head_to_chest: Quat, tail_lift: f32, clearance: f32, idle: f32) -> Quat {
        // Keep the pivot attached to the scalp, but let the lengths follow
        // the chest. Applying this more than once would overbend the chain.
        let base = if self.segment == 1 {
            head_to_chest * self.rest
        } else {
            self.rest
        };
        // Lift the lengths in an arc as the tail curls up behind her. This
        // needs to follow the current pose even when the springs lag behind.
        let i = self.segment - 1;
        let lift = tail_lift * [0.06, 0.56, 0.56, 0.38, 0.23][i]
            + clearance * [0.0, 0.8, 0.5, 0.15, 0.0][i];
        let pitch = rest_pitch(self.lane, self.segment, idle) + self.spring.angle.x - lift;
        base * Quat::from_axis_angle(self.pitch_axis, pitch)
            * Quat::from_axis_angle(self.yaw_axis, self.spring.angle.y)
    }
}

#[derive(Default, Clone)]
struct Spring {
    angle: Vec2,
    velocity: Vec2,
}

impl Spring {
    fn advance(&mut self, target: Vec2, dt: f32, rate: f32) {
        if dt <= 0.0 {
            return;
        }
        // Substeps keep the critically damped spring stable after a slow frame.
        let dt = dt.min(0.1);
        let steps = (dt * 120.0).ceil() as u32;
        let step = dt / steps as f32;
        for _ in 0..steps {
            let acceleration = (target - self.angle) * (rate * rate) - self.velocity * (2.0 * rate);
            self.velocity += acceleration * step;
            self.angle += self.velocity * step;
        }
    }
}

#[derive(Resource, Default, Clone)]
struct HairMotion {
    previous: Option<(f32, Vec2, Vec2)>,
    impulse: Vec2,
}

struct ReadingHair {
    motion: HairMotion,
    bones: Vec<(Entity, Spring, Quat)>,
}

fn angle_delta(current: f32, previous: f32) -> f32 {
    (current - previous + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI
}

fn target_angle(
    time: f32,
    effort: f32,
    idle: f32,
    motion_scale: f32,
    impulse: Vec2,
    lane: usize,
    segment: usize,
) -> Vec2 {
    let i = segment - 1;
    // At rest the middle sinks towards the back. Water draws it out at speed.
    let drag = [0.0, 0.09, 0.07, -0.04, -0.05][i] * (effort - 0.42) * (1.0 - idle);
    // Let a ripple travel down each lock. Adjacent locks share the current
    // but reach its crest at slightly different times.
    let phase = time * 2.15 - i as f32 * (1.10 - 0.10 * idle) + lane as f32 * (0.43 + 0.21 * idle);
    let swimming = [0.018, 0.06, 0.133, 0.206, 0.238][i] * (0.72 + 0.28 * effort);
    let settled = [0.035, 0.10, 0.17, 0.252, 0.315][i];
    let sway =
        Vec2::new(phase.sin(), (phase * 0.78 + 1.0).sin() * 0.45) * swimming.lerp(settled, idle);
    // A slower current crosses the loose ends from the other side. Its
    // crest drifts relative to the main wave, even when she treads water.
    let drift = time * 1.16 - i as f32 * 0.67 - lane as f32 * 0.32;
    let curl = Vec2::new(drift.sin(), drift.cos()) * [0.0, 0.0, 0.012, 0.022, 0.03][i];
    let inertia = impulse * [0.0, 0.37, 0.45, 0.72, 0.92][i];
    // Keep a sudden turn from folding the tips when both crests coincide.
    let bend = sway + curl + inertia - Vec2::X * drag;
    bend.clamp(Vec2::splat(-0.355), Vec2::splat(0.355)) * motion_scale
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct HairExtension {
    // Packed as time, motion scale, swim effort, hurt tint; matches hair.wesl.
    #[uniform(100)]
    pub settings: Vec4,
}

impl MaterialExtension for HairExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/hair.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

pub(crate) type HairMaterial = ExtendedMaterial<StandardMaterial, HairExtension>;

pub struct HairPlugin;

impl Plugin for HairPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<HairMaterial>::default())
            .init_resource::<HairMotion>()
            .add_systems(
                Update,
                (bind, currents).chain().after(crate::presentation::prepare),
            )
            .add_systems(
                PostUpdate,
                flow.after(AnimationSystems)
                    .after(crate::assets::correct_bones)
                    .before(TransformSystems::Propagate),
            );
    }
}

fn bind(
    mut commands: Commands,
    surfaces: Query<
        (
            Entity,
            &CharacterSurface,
            &bevy::gltf::GltfMaterialName,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Added<CharacterSurface>,
    >,
    standard: Res<Assets<StandardMaterial>>,
    mut hair: ResMut<Assets<HairMaterial>>,
) {
    for (entity, surface, name, handle) in &surfaces {
        if surface.actor != Actor::Sabrina || name.0 != "Sabrina_Hair" {
            continue;
        }
        let Some(source) = standard.get(&handle.0) else {
            warn!("Hair surface has no loaded base material");
            continue;
        };
        let mut base = source.clone();
        base.alpha_mode = AlphaMode::Opaque;
        base.metallic = 0.0;
        base.perceptual_roughness = 0.43;
        base.reflectance = 0.4;
        base.anisotropy_strength = 0.35;
        base.anisotropy_texture = None;
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(hair.add(ExtendedMaterial {
                    base,
                    extension: HairExtension {
                        settings: Vec4::ZERO,
                    },
                })),
                bevy::light::NotShadowCaster,
            ));
    }
}

fn flow(
    rendered: Res<Presentation>,
    preferences: Res<Preferences>,
    ui: Res<crate::app::SessionUi>,
    mut motion: ResMut<HairMotion>,
    joints: Query<(&Name, &Transform), (With<HairGuide>, Without<HairBone>)>,
    mut bones: Query<(Entity, &mut Transform, &mut HairBone)>,
    mut reading: Local<Option<ReadingHair>>,
) {
    if ui.loaded && ui.screen.is_reading() {
        if reading.is_none() {
            *reading = Some(ReadingHair {
                motion: motion.clone(),
                bones: bones
                    .iter()
                    .map(|(entity, transform, bone)| {
                        (entity, bone.spring.clone(), transform.rotation)
                    })
                    .collect(),
            });
        }
    } else if let Some(saved) = reading.take() {
        *motion = saved.motion;
        for (entity, spring, rotation) in saved.bones {
            if let Ok((_, mut transform, mut bone)) = bones.get_mut(entity) {
                bone.spring = spring;
                transform.rotation = rotation;
            }
        }
        if ui.scene_paused() {
            return;
        }
    }
    if bones.is_empty() {
        return;
    }
    // Neck and Head have aligned rest axes in Sabrina's rig. Sample their
    // local rotations after animation blends and gameplay gaze corrections.
    let mut spine = Quat::IDENTITY;
    let mut chest = Quat::IDENTITY;
    let mut neck = Quat::IDENTITY;
    let mut head = Quat::IDENTITY;
    for (name, transform) in &joints {
        match name.as_str() {
            "Spine" => spine = transform.rotation,
            "Chest" => chest = transform.rotation,
            "Neck" => neck = transform.rotation,
            "Head" => head = transform.rotation,
            _ => {}
        }
    }
    let back_pitch = -(spine * chest).to_scaled_axis().z;
    let head_to_chest = (neck * head).inverse();
    let time = rendered.0.session.time;
    let sabrina = &rendered.0.sabrina;
    let tail_lift = -(sabrina.maneuver.tail_bend(0) + sabrina.maneuver.tail_bend(1)).min(0.0);
    let velocity = Vec2::new(sabrina.motion.velocity.x, sabrina.motion.velocity.y);
    let heading = Vec2::new(sabrina.swimming.pitch, sabrina.swimming.yaw);
    let (previous_time, previous_velocity, previous_heading) =
        motion.previous.unwrap_or((time, velocity, heading));
    let dt = time - previous_time;
    if dt == 0.0 && ui.scene_paused() && motion.previous.is_some() {
        return;
    }
    motion.previous = Some((time, velocity, heading));
    let reset = !(0.0..=0.5).contains(&dt);
    if reset {
        motion.impulse = Vec2::ZERO;
    } else if dt > 0.0 {
        let acceleration = (velocity - previous_velocity) / dt;
        let turn = Vec2::new(
            angle_delta(heading.x, previous_heading.x),
            angle_delta(heading.y, previous_heading.y),
        ) / dt;
        let desired = Vec2::new(-turn.x * 0.035 - acceleration.y * 0.003, -turn.y * 0.018)
            .clamp(Vec2::splat(-0.10), Vec2::splat(0.10));
        motion.impulse = motion.impulse.lerp(desired, 1.0 - (-dt * 5.0).exp());
    }
    let motion_scale = if preferences.reduced_motion {
        0.25
    } else {
        1.0
    };
    let effort = (velocity.length() / 7.2).clamp(0.0, 1.0);
    // Ease into a lower drape as she comes upright and loses forward speed.
    let rest = ((heading.x - 0.2) / 0.45).clamp(0.0, 1.0) * (1.0 - 2.0 * effort).max(0.0);
    let idle = rest * rest * (3.0 - 2.0 * rest);
    let mut inward = [0.0; HAIR_CHAINS];
    for (_, _, mut bone) in &mut bones {
        if reset {
            bone.spring = Spring::default();
        } else if dt > 0.0 {
            let target = target_angle(
                time,
                effort,
                idle,
                motion_scale,
                motion.impulse,
                bone.lane,
                bone.segment,
            );
            // Roots respond first. The ends keep drifting after a stop.
            let rate = 11.0 - 1.2 * bone.segment as f32;
            bone.spring.advance(target, dt, rate);
        }
        // A bend near the scalp moves more of the lock than one near its tip.
        let remaining = (HAIR_SEGMENTS + 1 - bone.segment) as f32 / HAIR_SEGMENTS as f32;
        inward[bone.lane] += bone.spring.angle.x * remaining;
    }
    // Project the whole lock once, leaving the springs and tip ripple free.
    // A held pose can still be blending in even when simulation time is fixed.
    for (_, mut transform, bone) in &mut bones {
        let lift = clearance(back_pitch, inward[bone.lane], idle);
        transform.rotation = bone.rotation(head_to_chest, tail_lift, lift, idle);
    }
}

fn settings(time: f32, speed: f32, reduced_motion: bool, hurt: f32) -> Vec4 {
    Vec4::new(
        time,
        if reduced_motion { 0.25 } else { 1.0 },
        (speed / 7.2).clamp(0.0, 1.0),
        hurt.clamp(0.0, 1.0),
    )
}

fn currents(
    rendered: Res<Presentation>,
    preferences: Res<Preferences>,
    mut materials: ResMut<Assets<HairMaterial>>,
    surfaces: Query<&MeshMaterial3d<HairMaterial>>,
) {
    let next = settings(
        rendered.0.session.time,
        rendered.0.sabrina.motion.velocity.length(),
        preferences.reduced_motion,
        rendered.0.sabrina.vitality.hurt_flash,
    );
    for handle in &surfaces {
        if materials
            .get(&handle.0)
            .is_some_and(|material| material.extension.settings != next)
        {
            let mut material = materials.get_mut(&handle.0).unwrap();
            material.extension.settings = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_preserves_textures_motion_damage_and_unchanged_assets() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<StandardMaterial>()
            .init_asset::<HairMaterial>()
            .init_resource::<Preferences>()
            .init_resource::<Presentation>()
            .add_systems(Update, (bind, currents).chain());
        let texture = Handle::<Image>::default();
        let normal = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(texture.clone()),
                normal_map_texture: Some(texture.clone()),
                ..default()
            });
        let entity = app
            .world_mut()
            .spawn((
                CharacterSurface {
                    actor: Actor::Sabrina,
                    normal: normal.clone(),
                    hurt: normal.clone(),
                },
                bevy::gltf::GltfMaterialName("Sabrina_Hair".into()),
                MeshMaterial3d(normal),
            ))
            .id();
        app.update();
        let handle = app
            .world()
            .get::<MeshMaterial3d<HairMaterial>>(entity)
            .unwrap()
            .0
            .clone();
        app.world_mut()
            .resource_mut::<Presentation>()
            .0
            .sabrina
            .vitality
            .hurt_flash = 1.0;
        app.update();
        let material = app
            .world()
            .resource::<Assets<HairMaterial>>()
            .get(&handle)
            .unwrap();
        assert_eq!(material.extension.settings.w, 1.0);
        assert_eq!(material.base.base_color_texture, Some(texture.clone()));
        assert_eq!(material.base.normal_map_texture, Some(texture));
        assert_eq!(material.base.anisotropy_strength, 0.35);
        assert_eq!(material.base.alpha_mode, AlphaMode::Opaque);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<AssetEvent<HairMaterial>>>()
            .clear();
        app.update();
        assert!(
            !app.world_mut()
                .resource_mut::<Messages<AssetEvent<HairMaterial>>>()
                .drain()
                .any(|event| matches!(event, AssetEvent::Modified { .. }))
        );
    }

    #[test]
    fn currents_use_simulation_time_and_bound_motion_and_damage() {
        assert_eq!(
            settings(3.0, 100.0, false, 5.0),
            Vec4::new(3.0, 1.0, 1.0, 1.0)
        );
        assert_eq!(
            settings(3.0, 0.0, true, 0.0),
            Vec4::new(3.0, 0.25, 0.0, 0.0)
        );
        assert_eq!(
            settings(3.0, -4.0, true, -2.0),
            Vec4::new(3.0, 0.25, 0.0, 0.0)
        );
        assert!(!HairExtension::enable_prepass());
        assert!(!HairExtension::enable_shadows());
    }

    #[test]
    fn hair_names_match_the_five_by_five_rig() {
        for lane in 0..HAIR_CHAINS {
            for segment in 1..=HAIR_SEGMENTS {
                assert!(
                    HairBone::new(
                        &format!("Hair_{lane}_{segment}"),
                        Quat::IDENTITY,
                        Quat::IDENTITY
                    )
                    .is_some()
                );
            }
        }
        for name in ["Head", "Hair_Back_1", "Hair_5_1", "Hair_0_0", "Hair_0_6"] {
            assert!(HairBone::new(name, Quat::IDENTITY, Quat::IDENTITY).is_none());
        }
    }

    #[test]
    fn reading_restores_hair_springs_and_motion_history() {
        use crate::app::{Screen, SessionUi};

        let mut app = App::new();
        app.init_resource::<Presentation>()
            .init_resource::<Preferences>()
            .init_resource::<HairMotion>()
            .insert_resource(SessionUi {
                loaded: true,
                screen: Screen::Pause,
                ..default()
            })
            .add_systems(Update, flow);
        let bone = app
            .world_mut()
            .spawn((
                Transform::default(),
                HairBone::new("Hair_0_1", Quat::IDENTITY, Quat::IDENTITY).unwrap(),
            ))
            .id();
        for step in 0..30 {
            app.world_mut()
                .resource_mut::<Presentation>()
                .0
                .session
                .time = 10.0 + step as f32 / 60.0;
            app.update();
        }
        let saved_world = app.world().resource::<Presentation>().0.clone();
        let saved_motion = app.world().resource::<HairMotion>().clone();
        let saved_spring = app.world().get::<HairBone>(bone).unwrap().spring.clone();
        let saved_transform = *app.world().get::<Transform>(bone).unwrap();
        for reduced_motion in [false, true] {
            app.world_mut().resource_mut::<Preferences>().reduced_motion = reduced_motion;
            app.world_mut().resource_mut::<SessionUi>().screen = Screen::Help;
            for step in 0..60 {
                let mut rendered = app.world_mut().resource_mut::<Presentation>();
                rendered.0.session.time = if reduced_motion {
                    11.5
                } else {
                    step as f32 / 60.0
                };
                rendered.0.sabrina.motion.velocity = reef_sim::v(4.0, 1.0);
                app.update();
            }
            assert_ne!(
                app.world().get::<Transform>(bone).unwrap().rotation,
                saved_transform.rotation
            );
            app.world_mut().resource_mut::<SessionUi>().screen = Screen::Credits;
            app.update();
            app.world_mut().resource_mut::<SessionUi>().screen = Screen::Pause;
            app.world_mut().resource_mut::<Presentation>().0 = saved_world.clone();
            for _ in 0..3 {
                app.update();
                let spring = &app.world().get::<HairBone>(bone).unwrap().spring;
                let motion = app.world().resource::<HairMotion>();
                assert_eq!(spring.angle, saved_spring.angle);
                assert_eq!(spring.velocity, saved_spring.velocity);
                assert_eq!(motion.previous, saved_motion.previous);
                assert_eq!(motion.impulse, saved_motion.impulse);
                assert_eq!(
                    *app.world().get::<Transform>(bone).unwrap(),
                    saved_transform
                );
            }
        }
        app.world_mut().resource_mut::<SessionUi>().screen = Screen::Playing;
        app.world_mut()
            .resource_mut::<Presentation>()
            .0
            .session
            .time += 1.0 / 60.0;
        app.update();
        assert_ne!(
            app.world().get::<Transform>(bone).unwrap().rotation,
            saved_transform.rotation
        );
    }

    #[test]
    fn head_turns_leave_the_free_hair_aligned_with_the_chest() {
        let rest = Quat::from_rotation_z(3.1);
        let neck = Quat::from_rotation_y(0.16);
        let head = Quat::from_rotation_z(-0.88);
        let correction = (neck * head).inverse();
        for lane in 0..HAIR_CHAINS {
            let root = HairBone::new(&format!("Hair_{lane}_1"), rest, rest).unwrap();
            let child = HairBone::new(&format!("Hair_{lane}_2"), rest, Quat::IDENTITY).unwrap();
            let bent = neck * head * root.rotation(correction, 0.0, 0.0, 0.0);
            assert!(bent.angle_between(root.rotation(Quat::IDENTITY, 0.0, 0.0, 0.0)) < 0.001);
            assert_eq!(
                child.rotation(correction, 0.0, 0.0, 0.0),
                child.rotation(Quat::IDENTITY, 0.0, 0.0, 0.0)
            );
        }
    }

    #[test]
    fn tail_lift_clears_the_tips_without_pulling_the_roots_off_the_scalp() {
        let mut straight = Quat::IDENTITY;
        let mut curled = Quat::IDENTITY;
        for segment in 1..=HAIR_SEGMENTS {
            let bone = HairBone::new(&format!("Hair_2_{segment}"), Quat::IDENTITY, Quat::IDENTITY)
                .unwrap();
            straight *= bone.rotation(Quat::IDENTITY, 0.0, 0.0, 0.0);
            curled *= bone.rotation(Quat::IDENTITY, 0.86, 0.0, 0.0);
            if segment == 1 {
                assert!(straight.angle_between(curled) < 0.06);
            }
        }
        assert!((curled * Vec3::NEG_X).y > 0.95);
        assert!(straight.angle_between(curled) > 1.4);
    }

    #[test]
    fn curls_settle_after_a_stop_and_only_lift_near_the_body() {
        let target = |effort| target_angle(0.2, effort, 0.0, 1.0, Vec2::ZERO, 2, 2);
        assert!(target(0.0).x > target(1.0).x);
        assert_eq!(clearance(0.0, -0.1, 0.0), 0.0);
        assert!(clearance(0.0, 0.1, 0.0) > 0.0);
        assert!(clearance(0.15, 0.1, 0.0) > clearance(0.0, 0.1, 0.0));
        assert!(clearance(-0.15, 0.1, 0.0) < clearance(0.0, 0.1, 0.0));
    }

    #[test]
    fn idle_hair_hangs_closer_and_ripples_even_without_input() {
        let idle =
            |time, lane, segment| target_angle(time, 0.0, 1.0, 1.0, Vec2::ZERO, lane, segment);
        assert!(rest_pitch(2, 1, 1.0).abs() < rest_pitch(2, 1, 0.0).abs());
        assert!(idle(0.0, 0, 5).distance(idle(1.5, 0, 5)) > 0.4);
        assert!(idle(0.0, 2, 1).length() < 0.04);
        assert_ne!(idle(0.0, 0, 4), idle(0.0, 4, 4));
    }

    #[test]
    fn curls_ease_into_contact_and_drift_between_strokes() {
        // The extra lift eases in before the free swing reaches the back.
        let contact = |bend: f32| clearance(0.0, bend + 0.008, 0.0);
        assert_eq!(contact(-0.03), 0.0);
        assert!(contact(0.0) > 0.0 && contact(0.0) < 0.01);
        assert!((contact(0.03) - 0.03).abs() < 1e-6);

        // After one pitch cycle the ends still drift, but the roots haven't
        // acquired any extra lift from this secondary motion.
        let period = std::f32::consts::TAU / 2.15;
        let pitch = |time, link| target_angle(time, 0.0, 1.0, 1.0, Vec2::ZERO, 0, link).x;
        assert!((pitch(period, 1) - pitch(0.0, 1)).abs() < 1e-5);
        assert!((pitch(period, 5) - pitch(0.0, 5)).abs() > 0.01);
    }

    #[test]
    fn spring_freezes_at_pause_and_converges_without_overshoot() {
        let target = Vec2::new(0.12, -0.08);
        let mut spring = Spring::default();
        for _ in 0..300 {
            spring.advance(target, 1.0 / 60.0, 6.0);
            assert!(spring.angle.x >= 0.0 && spring.angle.x <= target.x + 0.00001);
            assert!(spring.angle.y <= 0.0 && spring.angle.y >= target.y - 0.00001);
        }
        assert!(spring.angle.distance(target) < 0.0001);
        let before = (spring.angle, spring.velocity);
        spring.advance(-target, 0.0, 6.0);
        assert_eq!((spring.angle, spring.velocity), before);
        spring.advance(-target, 10.0, 6.0);
        assert!(spring.angle.is_finite() && spring.velocity.is_finite());
    }

    #[test]
    fn currents_are_bounded_reduced_and_phase_delayed() {
        for time in [0.0, 1.0, 30.0, 1000.0] {
            for lane in 0..HAIR_CHAINS {
                for segment in 1..=HAIR_SEGMENTS {
                    let full = target_angle(time, 1.0, 0.0, 1.0, Vec2::ZERO, lane, segment);
                    let reduced = target_angle(time, 1.0, 0.0, 0.25, Vec2::ZERO, lane, segment);
                    assert!(full.length() < 0.31);
                    assert!(reduced.distance(full * 0.25) < 0.00001);
                    let extreme =
                        target_angle(time, 1.0, 0.0, 1.0, Vec2::splat(0.10), lane, segment);
                    assert!(extreme.abs().max_element() < 0.36);
                }
            }
        }
        assert_ne!(
            target_angle(1.0, 1.0, 0.0, 1.0, Vec2::ZERO, 0, 1),
            target_angle(1.0, 1.0, 0.0, 1.0, Vec2::ZERO, 0, 5),
        );
        assert!(angle_delta(-3.13, 3.13).abs() < 0.03);
    }

    #[test]
    fn spring_response_is_consistent_across_render_rates() {
        let target = Vec2::new(-0.12, 0.06);
        let mut slow = Spring::default();
        let mut fast = Spring::default();
        for _ in 0..30 {
            slow.advance(target, 1.0 / 30.0, 6.0);
        }
        for _ in 0..120 {
            fast.advance(target, 1.0 / 120.0, 6.0);
        }
        assert!(slow.angle.distance(fast.angle) < 0.0001);
        assert!(slow.velocity.distance(fast.velocity) < 0.0001);
    }
}
