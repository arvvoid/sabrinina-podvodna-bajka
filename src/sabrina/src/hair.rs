// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! A root-pinned braid with spring-damped flow and pose-dependent back clearance.
use crate::{
    assets::{Actor, CharacterSurface, CorrectBone},
    presentation::{Presentation, smoothstep},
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

pub(crate) const HAIR_SEGMENTS: usize = 10;

/// Spine, chest, neck and head share their rest axes. In their local frame
/// X points out of the back, Y follows the spine and Z runs across the body.
#[derive(Component)]
pub(crate) struct HairGuide;

#[derive(Component)]
pub(crate) struct HairBone {
    segment: usize,
    rest: Quat,
    spring: Spring,
}

impl HairBone {
    pub(crate) fn new(name: &str, rest: Quat) -> Option<Self> {
        let segment: usize = name.strip_prefix("Hair_0_")?.parse().ok()?;
        (1..=HAIR_SEGMENTS).contains(&segment).then(|| Self {
            segment: segment - 1,
            rest,
            spring: Spring::default(),
        })
    }
}

/// Positions and orientations relative to the animated chest. Compute them
/// from the local transforms before Bevy propagates this frame's pose.
struct Torso {
    head: Quat,
    scalp: Vec3,
    waist: Vec3,
    chest_to_root: Quat,
    tail_origin: Vec3,
    tail_normal: Vec3,
}

impl Torso {
    fn new(spine: Transform, chest: Transform, neck: Transform, head: Transform) -> Self {
        Self {
            head: neck.rotation * head.rotation,
            scalp: neck.transform_point(head.translation),
            waist: chest.rotation.inverse() * -chest.translation,
            chest_to_root: spine.rotation * chest.rotation,
            tail_origin: Vec3::ZERO,
            tail_normal: Vec3::X,
        }
    }

    fn with_tail(mut self, tail: Transform, next: Transform) -> Self {
        // Tail_1 is offset from the middle of the tail and its local Y
        // axis is oblique. The two actual pivots give the posed centerline.
        self.tail_origin = tail.translation;
        let axis = tail.rotation * next.translation;
        if axis.x > 0.0 {
            self.tail_normal = Vec3::Z.cross(axis).normalize_or(Vec3::X);
        }
        self
    }

    /// The shoulder blades lift above the waist, and the neck narrows
    /// above them. Blend to a separate contact plane at the tail root,
    /// which can move under the braid during dives and turns.
    fn clearance(&self, point: Vec3, radius: f32) -> f32 {
        let y = point.y;
        let shoulder =
            0.145 + 0.075 * smoothstep(-0.02, 0.23, y) - 0.11 * smoothstep(0.65, 0.92, y);
        let waist = self.chest_to_root * (point - self.waist);
        // The upper tail reaches 0.258 behind the origin at rest. The hip
        // fins are on the same joint, well inside this depth envelope.
        // Preserve the waist plane when the tail swings away from the back.
        let tail = self.tail_normal.dot(waist - self.tail_origin) + self.tail_origin.x;
        let back = waist.x.min(tail);
        let blend = smoothstep(-0.29, 0.15, y).min(smoothstep(0.15, 0.55, waist.y));
        (back - 0.26).lerp(point.x - shoulder, blend) - radius
    }

    fn keep_clear(&self, start: Vec3, rotation: Quat, length: f32, radius: f32) -> Quat {
        // Swing the link away from the back, without changing its length
        // or twisting the weave. The soft contact zone keeps the ends from
        // snapping as the swimmer rolls in and out of a turn.
        let direction = rotation * Vec3::Y;
        // A longer link can straddle the change in slope at the waist even
        // when both joints clear. A midpoint moves half as far as the tip.
        let clearance = |dir: Vec3| {
            let step = dir * length;
            let end = self.clearance(start + step, radius);
            let middle = self.clearance(start + step * 0.5, radius);
            end.min(2.0 * middle)
        };
        let distance = clearance(direction);
        let zone = 0.018;
        if distance >= zone {
            return rotation;
        }
        let push = if distance <= -zone {
            -distance
        } else {
            (zone - distance).powi(2) / (4.0 * zone)
        };
        let along = (direction - Vec3::X * direction.x).normalize_or(Vec3::NEG_Y);
        let swing = |x: f32| Vec3::X * x + along * (1.0 - x * x).sqrt();
        let gap = |x| clearance(swing(x));
        let mut x = (direction.x + push / length).min(1.0);
        // A rotated waist or sloping shoulder can still intersect the tip
        // after the initial push. Find the first clear swing toward +X.
        if gap(x) < -1e-6 {
            let mut inside = x;
            x = 1.0;
            for _ in 0..14 {
                let mid = 0.5 * (inside + x);
                if gap(mid) < 0.0 {
                    inside = mid;
                } else {
                    x = mid;
                }
            }
        }
        Quat::from_rotation_arc(direction, swing(x)) * rotation
    }
}

/// Fraction of the way from the nape to the loose tips.
fn fraction(index: usize) -> f32 {
    index as f32 / (HAIR_SEGMENTS - 1) as f32
}

fn braid_radius(t: f32) -> f32 {
    // The weave narrows toward the tie, then the separate ends fan out.
    0.12 - 0.034 * smoothstep(0.0, 0.7, t) + 0.028 * smoothstep(0.7, 0.9, t)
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

#[derive(Clone, Copy, PartialEq, Debug)]
struct MotionSample {
    time: f32,
    velocity: Vec2,
    heading: Vec2,
    roll: f32,
    head: Quat,
}

#[derive(Resource, Default, Clone)]
struct HairMotion {
    previous: Option<MotionSample>,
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

impl HairMotion {
    fn sample(&mut self, now: MotionSample) -> f32 {
        let last = self.previous.replace(now).unwrap_or(now);
        let dt = now.time - last.time;
        if !(0.0..=0.5).contains(&dt) {
            self.impulse = Vec2::ZERO;
        } else if dt > 0.0 {
            let acceleration = (now.velocity - last.velocity) / dt;
            let turn = Vec2::new(
                angle_delta(now.heading.x, last.heading.x),
                angle_delta(now.heading.y, last.heading.y),
            ) / dt;
            let roll = angle_delta(now.roll, last.roll) / dt;
            // Relative neck rotations catch gaze changes even when Sabrina
            // isn't swimming. Use the short arc across the yaw wrap.
            let nod = (now.head * last.head.inverse()).to_scaled_axis() / dt;
            let desired = Vec2::new(
                0.068 * turn.x - 0.009 * acceleration.y - 0.079 * nod.z,
                -0.055 * turn.y - 0.085 * nod.y + 0.004 * acceleration.x + 0.031 * roll,
            )
            .clamp_length_max(0.44);
            self.impulse = self.impulse.lerp(desired, 1.0 - (-dt * 5.0).exp());
        }
        dt
    }
}

struct Water {
    time: f32,
    effort: f32,
    idle: f32,
    tail_lift: f32,
    motion_scale: f32,
    impulse: Vec2,
}

impl Water {
    /// Angular offsets describe the tangent in the chest frame. A wave
    /// therefore travels down the braid without accumulating ten bends.
    fn current(&self, t: f32) -> Vec2 {
        let phase = self.time * 2.15 - t * (3.8 - 0.45 * self.idle);
        let amplitude = (0.024 + 0.282 * t * t) * (1.0 - 0.26 * self.effort);
        let sway = Vec2::new(phase.sin(), 0.84 * (phase * 0.78 + 1.0).sin());
        let drift = self.time * 1.16 - 2.4 * t;
        let curl = Vec2::new(drift.sin(), drift.cos()) * (0.075 * t);
        let inertia = self.impulse * (0.09 + 0.91 * t);
        (sway * amplitude + curl + inertia).clamp_length_max(0.6) * self.motion_scale
    }

    fn target(&self, t: f32) -> Vec2 {
        // Let the length coast after a stroke and settle back gradually.
        // Keep drag inside the spring, even for an abrupt change of pose.
        let drag = (0.12 * (1.0 - self.idle) + 0.31 * self.effort) * smoothstep(0.0, 0.5, t);
        self.current(t) + Vec2::X * drag
    }

    fn orientation(&self, bone: &HairBone, bind: Quat, head: Quat) -> Quat {
        let t = fraction(bone.segment);
        // Share the change of direction over the first three joints. The
        // nape follows the head, while the length settles behind the body.
        let follow = 0.34 * (1.0 - smoothstep(0.0, 0.34, t));
        let base = Quat::IDENTITY.slerp(head, follow) * bind;
        // Raise the free end as the tail sweeps up, including on held poses.
        let lift = self.tail_lift * (0.04 + 1.14 * smoothstep(0.04, 0.85, t));
        Quat::from_rotation_z(lift + bone.spring.angle.x)
            * Quat::from_rotation_x(bone.spring.angle.y)
            * base
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct HairExtension {
    // Time, motion scale, swim effort, hurt tint. Only the tint is read by hair.wesl.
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

pub(crate) fn is_hair_material(name: &str) -> bool {
    matches!(name, "Sabrina_Hair" | "Sabrina_Wisps")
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
        if surface.actor != Actor::Sabrina || !is_hair_material(&name.0) {
            continue;
        }
        let Some(source) = standard.get(&handle.0) else {
            warn!("Hair surface has no loaded base material");
            continue;
        };
        let mut base = source.clone();
        // Keep full depth coverage on the braid. Only the thin ribbons
        // use fractional coverage, so a strand can fade below a pixel.
        if name.0 == "Sabrina_Wisps" {
            base.alpha_mode = AlphaMode::Blend;
            base.base_color = base.base_color.with_alpha(0.62);
            base.cull_mode = None;
            base.double_sided = true;
        } else {
            base.alpha_mode = AlphaMode::Opaque;
        }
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
    joints: Query<
        (&Name, &Transform),
        (Or<(With<HairGuide>, With<CorrectBone>)>, Without<HairBone>),
    >,
    mut bones: Query<(Entity, &mut Transform, &mut HairBone)>,
    mut reading: Local<Option<ReadingHair>>,
) {
    if ui.loaded && ui.screen.is_reading() {
        if reading.is_none() {
            *reading = Some(ReadingHair {
                // The reading scene has its own clock. Start with still hair even
                // if that clock happens to match the paused game.
                motion: std::mem::take(&mut *motion),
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
    // Sample the current blended pose after gameplay gaze corrections.
    let mut spine = Transform::IDENTITY;
    let mut chest = Transform::IDENTITY;
    let mut neck = Transform::IDENTITY;
    let mut head = Transform::IDENTITY;
    let mut tail = Transform::IDENTITY;
    let mut next = Transform::IDENTITY;
    for (name, transform) in &joints {
        match name.as_str() {
            "Spine" => spine = *transform,
            "Chest" => chest = *transform,
            "Neck" => neck = *transform,
            "Head" => head = *transform,
            "Tail_1" => tail = *transform,
            "Tail_2" => next = *transform,
            _ => {}
        }
    }
    let body = Torso::new(spine, chest, neck, head).with_tail(tail, next);
    let time = rendered.0.session.time;
    let sabrina = &rendered.0.sabrina;
    if motion.previous.is_some_and(|last| last.time == time) && ui.scene_paused() {
        return;
    }
    let velocity = Vec2::new(sabrina.motion.velocity.x, sabrina.motion.velocity.y);
    let heading = Vec2::new(
        reef_sim::visual_pitch(sabrina),
        reef_sim::sabrina_visual_yaw(sabrina),
    );
    let first_pose = motion.previous.is_none();
    let dt = motion.sample(MotionSample {
        time,
        velocity,
        heading,
        roll: sabrina.maneuver.roll(),
        head: body.head,
    });
    let effort = (velocity.length() / 7.2).clamp(0.0, 1.0);
    let rest =
        ((sabrina.swimming.pitch - 0.2) / 0.45).clamp(0.0, 1.0) * (1.0 - 2.0 * effort).max(0.0);
    let water = Water {
        time,
        effort,
        idle: smoothstep(0.0, 1.0, rest),
        tail_lift: -(sabrina.maneuver.tail_bend(0) + sabrina.maneuver.tail_bend(1)).min(0.0),
        motion_scale: if preferences.reduced_motion {
            0.25
        } else {
            1.0
        },
        impulse: motion.impulse,
    };
    // ECS iteration order needn't match the hierarchy. Child translations
    // are the exported link lengths, so skinning follows the authored curve.
    let reset_springs = first_pose || !(0.0..=0.5).contains(&dt);
    let mut chain = [None; HAIR_SEGMENTS];
    for (entity, transform, mut bone) in &mut bones {
        chain[bone.segment] = Some((entity, transform.translation));
        let t = fraction(bone.segment);
        if reset_springs {
            // Seeking to another scene must not expose a frame of bind pose
            // or carry over the previous swimmer's velocity.
            bone.spring = Spring {
                angle: water.target(t),
                velocity: Vec2::ZERO,
            };
        } else if dt > 0.0 {
            bone.spring.advance(water.target(t), dt, 12.0 - 6.5 * t);
        }
    }
    let mut bind = Quat::IDENTITY;
    let mut parent = body.head;
    let mut pivot = body.scalp;
    for (i, link) in chain.iter().enumerate() {
        let Some((entity, offset)) = *link else { break };
        let Ok((_, mut transform, bone)) = bones.get_mut(entity) else {
            break;
        };
        pivot += parent * offset;
        bind *= bone.rest;
        // The tip has no child, so use the adjoining link's length there.
        let length = chain
            .get(i + 1)
            .copied()
            .flatten()
            .map_or(offset, |(_, v)| v)
            .length();
        let wanted = water.orientation(&bone, bind, body.head);
        let radius = braid_radius(fraction(i));
        let rotation = body.keep_clear(pivot, wanted, length.max(0.001), radius);
        transform.rotation = parent.inverse() * rotation;
        parent = rotation;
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
                MeshMaterial3d(normal.clone()),
            ))
            .id();
        let card = app
            .world_mut()
            .spawn((
                CharacterSurface {
                    actor: Actor::Sabrina,
                    normal: normal.clone(),
                    hurt: normal.clone(),
                },
                bevy::gltf::GltfMaterialName("Sabrina_Wisps".into()),
                MeshMaterial3d(normal),
            ))
            .id();
        app.update();
        let wisp = app
            .world()
            .get::<MeshMaterial3d<HairMaterial>>(card)
            .unwrap();
        let wisps = app
            .world()
            .resource::<Assets<HairMaterial>>()
            .get(&wisp.0)
            .unwrap();
        assert_eq!(wisps.base.alpha_mode, AlphaMode::Blend);
        assert!(wisps.base.double_sided && wisps.base.cull_mode.is_none());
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
    fn hair_names_match_the_braid() {
        for segment in 1..=HAIR_SEGMENTS {
            let bone = HairBone::new(&format!("Hair_0_{segment}"), Quat::IDENTITY).unwrap();
            assert_eq!(bone.segment, segment - 1);
        }
        for name in ["Head", "Hair_Back_1", "Hair_1_1", "Hair_0_0", "Hair_0_11"] {
            assert!(HairBone::new(name, Quat::IDENTITY).is_none());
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
        for (name, height) in [("Chest", 0.54), ("Neck", 0.54), ("Head", 0.298)] {
            app.world_mut().spawn((
                Name::new(name),
                Transform::from_xyz(0.0, height, 0.0),
                HairGuide,
            ));
        }
        let bone = app
            .world_mut()
            .spawn((
                Transform::from_xyz(0.244, 0.177, -0.035),
                HairBone::new("Hair_0_1", Quat::from_rotation_z(2.85)).unwrap(),
            ))
            .id();
        // Pause just before the reduced-motion reading pose at 11.5 s. A time
        // jump alone won't tell the springs that the scene has changed.
        for step in 0..30 {
            app.world_mut()
                .resource_mut::<Presentation>()
                .0
                .session
                .time = 11.0 + step as f32 / 60.0;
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
                if step == 0 {
                    let spring = &app.world().get::<HairBone>(bone).unwrap().spring;
                    assert_eq!(spring.velocity, Vec2::ZERO);
                    assert_eq!(app.world().resource::<HairMotion>().impulse, Vec2::ZERO);
                }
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

    fn water() -> Water {
        Water {
            time: 0.0,
            effort: 0.0,
            idle: 1.0,
            tail_lift: 0.0,
            motion_scale: 1.0,
            impulse: Vec2::ZERO,
        }
    }

    #[test]
    fn head_turns_carry_the_nape_and_release_the_length() {
        let water = water();
        let bind = Quat::from_rotation_z(2.85);
        let turn = Quat::from_rotation_y(0.3) * Quat::from_rotation_z(-0.88);
        let delta = |name| {
            let bone = HairBone::new(name, bind).unwrap();
            let moved = water.orientation(&bone, bind, turn);
            moved.angle_between(water.orientation(&bone, bind, Quat::IDENTITY))
        };
        assert!(delta("Hair_0_1") > 0.2);
        assert!(delta("Hair_0_2") < delta("Hair_0_1"));
        assert!(delta("Hair_0_5") < 0.001);
    }

    #[test]
    fn tail_lift_and_swimming_drag_clear_the_free_end() {
        let still = water();
        let curled = Water {
            tail_lift: 0.86,
            ..water()
        };
        let swim = Water {
            idle: 0.0,
            effort: 1.0,
            ..water()
        };
        let bind = Quat::from_rotation_z(std::f32::consts::PI);
        let delta = |water: &Water, name| {
            let mut bone = HairBone::new(name, bind).unwrap();
            let before = still.orientation(&bone, bind, Quat::IDENTITY);
            let t = fraction(bone.segment);
            bone.spring.angle = water.target(t) - water.current(t);
            let after = water.orientation(&bone, bind, Quat::IDENTITY);
            (after * before.inverse()).to_scaled_axis().z
        };
        assert!(delta(&curled, "Hair_0_1").abs() < 0.05);
        assert!(delta(&curled, "Hair_0_10") > 0.9);
        assert_eq!(delta(&swim, "Hair_0_1"), 0.0);
        assert!(delta(&swim, "Hair_0_7") > 0.4);
    }

    #[test]
    fn braking_settles_gradually_instead_of_dropping_the_tip_in_one_frame() {
        let swim = Water {
            idle: 0.0,
            effort: 1.0,
            motion_scale: 0.0,
            ..water()
        };
        let rest = Water {
            motion_scale: 0.0,
            ..water()
        };
        let mut tip = Spring {
            angle: swim.target(1.0),
            velocity: Vec2::ZERO,
        };
        tip.advance(rest.target(1.0), 1.0 / 60.0, 5.5);
        assert!(tip.angle.x > 0.4 && tip.angle.x < 0.43);
        for _ in 0..120 {
            tip.advance(rest.target(1.0), 1.0 / 60.0, 5.5);
        }
        assert!(tip.angle.length() < 0.001);
    }

    #[test]
    fn loose_ends_clear_the_posed_tail_and_hip_fins_during_a_turn() {
        let chest = Transform::from_xyz(0.0, 0.54, 0.0);
        let torso = Torso::new(Transform::IDENTITY, chest, chest, Transform::IDENTITY);
        let start = Vec3::new(0.415, -0.54, 0.0);
        let length = 0.187;
        let radius = braid_radius(1.0);
        let tip = start - Vec3::Y * length;
        assert!(torso.clearance(tip, radius) > 0.0);
        let tail = Transform::from_xyz(-0.24, 0.0, 0.0).with_rotation(Quat::from_rotation_z(0.25));
        let posed = torso.with_tail(tail, Transform::from_xyz(0.0, -0.538, 0.0));
        assert!(posed.clearance(start, radius) > 0.0);
        assert!(posed.clearance(tip, radius) < -0.02);
        let bind = Quat::from_rotation_z(std::f32::consts::PI);
        let rotation = posed.keep_clear(start, bind, length, radius);
        for i in 0..=10 {
            let p = start + rotation * Vec3::Y * (length * i as f32 / 10.0);
            assert!(posed.clearance(p, radius) >= -1e-5);
        }
    }

    #[test]
    fn contact_preserves_weave_and_length_at_the_shoulder_and_waist() {
        let lift = Transform::from_xyz(0.0, 0.54, 0.0);
        for (height, back, radius, bend) in [
            (0.65, 0.315, 0.09, 0.0),
            (-0.36, 0.32, 0.05, 0.0),
            (-0.36, 0.32, 0.05, -0.4),
        ] {
            let spine = Transform::from_rotation(Quat::from_rotation_z(bend));
            let torso = Torso::new(spine, lift, lift, Transform::IDENTITY);
            let start = Vec3::new(back, height, 0.0);
            let rotation = Quat::from_rotation_z(2.87);
            let length = 0.16;
            let tip = |rot: Quat| start + rot * Vec3::Y * length;
            assert!(torso.clearance(start, radius) >= 0.0);
            assert!(torso.clearance(tip(rotation), radius) < 0.0);
            let contact = torso.keep_clear(start, rotation, length, radius);
            assert!(torso.clearance(tip(contact), radius) > -0.0001);
            assert!((start.distance(tip(contact)) - length).abs() < 0.0001);
            assert!(contact.mul_vec3(Vec3::Z).distance(Vec3::Z) < 0.0001);
            let free = start + Vec3::X * 0.3;
            assert_eq!(torso.keep_clear(free, rotation, length, radius), rotation);
        }
    }

    #[test]
    fn idle_current_reaches_the_tip_with_a_delay() {
        let start = water();
        let later = Water {
            time: 1.5,
            ..water()
        };
        assert!(start.current(1.0).distance(later.current(1.0)) > 0.25);
        assert!(start.current(0.0).length() < 0.04);
        assert!(start.current(1.0).length() > start.current(0.0).length());
        let next = Water {
            time: std::f32::consts::TAU / 2.15,
            ..water()
        };
        assert!((start.current(0.0).x - next.current(0.0).x).abs() < 1e-5);
        assert!((start.current(1.0).x - next.current(1.0).x).abs() > 0.01);
    }

    #[test]
    fn head_turn_and_acceleration_give_a_decaying_impulse() {
        let mut motion = HairMotion::default();
        let still = MotionSample {
            time: 0.0,
            velocity: Vec2::ZERO,
            heading: Vec2::ZERO,
            roll: 0.0,
            head: Quat::IDENTITY,
        };
        assert_eq!(motion.sample(still), 0.);
        let turn = MotionSample {
            time: 0.02,
            head: Quat::from_rotation_y(0.1),
            velocity: Vec2::Y,
            ..still
        };
        motion.sample(turn);
        assert!(motion.impulse.x < 0.0 && motion.impulse.y < 0.0);
        let initial = motion.impulse.length();
        motion.sample(MotionSample { time: 0.22, ..turn });
        assert!(motion.impulse.length() < initial * 0.5);
        motion.sample(still);
        assert_eq!(motion.impulse, Vec2::ZERO);
        assert!(angle_delta(-3.13, 3.13).abs() < 0.03);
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
    fn currents_are_bounded_reduced_and_smooth_across_joints() {
        for frame in 0..300 {
            let full = Water {
                time: frame as f32 / 30.0,
                impulse: Vec2::new(0.32, -0.30),
                ..water()
            };
            let reduced = Water {
                motion_scale: 0.25,
                ..full
            };
            for index in 0..HAIR_SEGMENTS {
                let t = fraction(index);
                let angle = full.current(t);
                assert!(angle.length() <= 0.601);
                assert!(reduced.current(t).distance(angle * 0.25) < 0.00001);
                if index > 0 {
                    assert!(angle.distance(full.current(fraction(index - 1))) < 0.26);
                }
            }
        }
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
