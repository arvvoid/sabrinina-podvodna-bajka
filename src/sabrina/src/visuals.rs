// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Stage lighting, actor transforms and pooled effects sampled from presentation.
use crate::{
    app::{Options, Screen, SessionUi},
    assets::{Actor, ActorVisual, CharacterSurface},
    presentation::Presentation,
    settings::Preferences,
};
use bevy::{
    anti_alias::fxaa::Fxaa,
    camera::{Hdr, ScalingMode},
    light::{
        CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster, NotShadowReceiver,
        ShadowFilteringMethod,
    },
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, ShaderType},
        view::{
            Tonemapping,
            screenshot::{Screenshot, save_to_disk},
        },
    },
    shader::ShaderRef,
};
use reef_sim as sim;

fn background_fog() -> DistanceFog {
    DistanceFog {
        color: Color::srgb(0.025, 0.38, 0.48),
        // Camera z is 36; keep the full playable width clear, including its corners.
        falloff: FogFalloff::Linear {
            start: 46.0,
            end: 76.0,
        },
        ..default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct WaterParams {
    clock: Vec4,
    color: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct WaterMaterial {
    #[uniform(0)]
    pub params: WaterParams,
    pub alpha: AlphaMode,
}

impl Material for WaterMaterial {
    fn enable_shadows() -> bool {
        false
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        // Distant creatures turn through both faces of the quad.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct ReefExtension {
    #[uniform(100)]
    pub caustics: Vec4,
    #[uniform(101)]
    pub sabrina: Vec4,
    #[texture(102)]
    #[sampler(103)]
    pub light_map: Handle<Image>,
}

impl MaterialExtension for ReefExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/reef.wesl".into()
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct CrystalExtension {
    #[uniform(100)]
    pub settings: Vec4,
}

impl MaterialExtension for CrystalExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/crystal.wesl".into()
    }
}

type CrystalMaterial = ExtendedMaterial<StandardMaterial, CrystalExtension>;

#[derive(Component)]
struct MagicLight;

pub(crate) type ReefMaterial = ExtendedMaterial<StandardMaterial, ReefExtension>;

#[derive(Component, Clone, Copy, Debug)]
pub(crate) enum Effect {
    Backdrop,
    Shaft(usize),
    Distant(usize),
    Wave,
    Song(usize),
    Glow,
    Wake,
    Shield(usize),
    JellyBubble(usize),
    JellyHealth(usize),
    Trail(usize),
    Spark,
    Pop(usize),
    Plankton,
    Note(usize),
    Burst,
}

#[derive(Component)]
struct Sun {
    shadow_layer: bool,
}

#[derive(Resource, Clone)]
struct Trail {
    points: [Vec3; 24],
    previous: Vec3,
    time: f32,
    flying: bool,
}

pub struct ReefPlugin;

impl Plugin for ReefPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            crate::caustics::CausticsPlugin,
            crate::particles::ParticlePlugin,
            MaterialPlugin::<WaterMaterial>::default(),
            MaterialPlugin::<ReefMaterial>::default(),
            MaterialPlugin::<CrystalMaterial>::default(),
        ))
        .insert_resource(Trail {
            points: [Vec3::ZERO; 24],
            previous: Vec3::ZERO,
            time: 0.0,
            flying: false,
        })
        .add_systems(Update, setup.in_set(crate::loading::LoadResources))
        .add_systems(
            Update,
            (bind_reef, actors, effects, lighting, crystal_light, capture)
                .chain()
                .after(crate::loading::LoadResources)
                .run_if(crate::loading::resources_allowed)
                .after(crate::presentation::prepare),
        );
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<WaterMaterial>>,
    mut solid: ResMut<Assets<StandardMaterial>>,
    preferences: Res<Preferences>,
    options: Res<Options>,
) {
    let close = options
        .capture
        .as_deref()
        .is_some_and(|k| k.starts_with("graphics-") || k.starts_with("pose-") || k == "rig");
    let portrait = options
        .capture
        .as_deref()
        .is_some_and(|k| k.starts_with("pose-face"));
    let casting = options.capture.as_deref() == Some("throw");
    // A single cascade covers the fixed orthographic stage.
    commands.insert_resource(DirectionalLightShadowMap {
        size: quality_shadow_map_size(preferences.quality),
    });
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: 180.0,
        ..default()
    });
    let mut camera = commands.spawn((
        Camera3d {
            depth_texture_usages: (bevy::render::render_resource::TextureUsages::RENDER_ATTACHMENT
                | bevy::render::render_resource::TextureUsages::TEXTURE_BINDING)
                .into(),
            ..default()
        },
        crate::caustics::CausticsSettings::default(),
        Hdr,
        bevy::core_pipeline::prepass::DepthPrepass,
        Tonemapping::Reinhard,
        ShadowFilteringMethod::Gaussian,
        quality_msaa(preferences.quality),
        Fxaa {
            enabled: preferences.quality == 1,
            ..default()
        },
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: if portrait {
                    1.65
                } else if close {
                    7.5
                } else if casting {
                    11.0
                } else {
                    19.5
                },
            },
            far: 150.0,
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(
            0.0,
            if portrait {
                9.55
            } else if close || casting {
                8.5
            } else {
                9.2
            },
            36.0,
        ),
        background_fog(),
    ));
    if options.direct_draw {
        // Direct draws (the DX12 default) avoid wgpu's per-frame DX12
        // indirect-argument validation pass. Bevy requires it at spawn time.
        camera.insert(bevy::render::view::NoIndirectDrawing);
    }
    // Broad scattered light remains visible in shadow. Splitting the sunlight
    // limits shadow contrast without raising the brightness of lit skin/hair.
    for shadow_layer in [true, false] {
        commands.spawn((
            Sun { shadow_layer },
            DirectionalLight {
                color: Color::WHITE,
                illuminance: 4800.0 * sunlight_weight(shadow_layer, preferences.quality),
                shadow_maps_enabled: shadow_layer && preferences.quality > 0,
                contact_shadows_enabled: false,
                shadow_depth_bias: 0.005,
                shadow_normal_bias: 0.4,
                ..default()
            },
            CascadeShadowConfigBuilder {
                num_cascades: 1,
                maximum_distance: 80.0,
                ..default()
            }
            .build(),
            Transform::from_rotation(Quat::from_euler(
                EulerRot::YXZ,
                -25_f32.to_radians(),
                -38_f32.to_radians(),
                -20_f32.to_radians(),
            )),
        ));
    }
    commands.spawn((
        DirectionalLight {
            color: Color::WHITE,
            illuminance: 850.0,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::YXZ,
            160_f32.to_radians(),
            25_f32.to_radians(),
            0.0,
        )),
    ));
    commands.spawn((
        MagicLight,
        PointLight {
            color: Color::WHITE,
            intensity: 0.0,
            range: 5.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
    ));
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let mut plane = |effect, kind, seed, position: Vec3, scale: Vec3, alpha| {
        let mat = mats.add(WaterMaterial {
            params: WaterParams {
                clock: Vec4::new(0.0, kind, seed, 1.0),
                color: Vec4::ONE,
            },
            alpha,
        });
        commands.spawn((
            effect,
            NotShadowCaster,
            NotShadowReceiver,
            Mesh3d(quad.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(position).with_scale(scale),
        ));
    };
    plane(
        Effect::Backdrop,
        0.0,
        0.0,
        Vec3::new(0.0, 10.0, -25.0),
        Vec3::new(40.0, 24.0, 1.0),
        AlphaMode::Opaque,
    );
    for i in 0..6 {
        plane(
            Effect::Shaft(i),
            1.0,
            i as f32,
            Vec3::new(-11.0 + i as f32 * 5.0, 11.0, -8.0 - i as f32 * 0.15),
            Vec3::new(3.0 + (i % 2) as f32, 22.0, 1.0),
            AlphaMode::Add,
        );
    }
    for i in 0..18 {
        plane(
            Effect::Distant(i),
            3.0,
            i as f32,
            Vec3::ZERO,
            Vec3::ONE,
            AlphaMode::Blend,
        );
    }
    for (effect, kind) in [
        (Effect::Wave, 4.0),
        (Effect::Glow, 6.0),
        (Effect::Wake, 7.0),
        (Effect::Burst, 9.0),
    ] {
        plane(effect, kind, 0.0, Vec3::ZERO, Vec3::ONE, AlphaMode::Add);
    }
    for i in 0..3 {
        plane(
            Effect::Song(i),
            5.0,
            0.0,
            Vec3::ZERO,
            Vec3::ONE,
            AlphaMode::Add,
        );
    }
    for i in 0..72 {
        plane(
            Effect::Shield(i),
            8.0,
            0.0,
            Vec3::ZERO,
            Vec3::ONE,
            AlphaMode::Add,
        );
    }
    for i in 0..sim::JELLY_COUNT {
        plane(
            Effect::JellyBubble(i),
            11.0,
            0.0,
            Vec3::ZERO,
            Vec3::ONE,
            AlphaMode::Blend,
        );
        plane(
            Effect::JellyHealth(i),
            10.0,
            0.0,
            Vec3::ZERO,
            Vec3::ONE,
            AlphaMode::Blend,
        );
    }
    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(12, 8));
    // The original song uses small eighth notes, not particle dots.
    let stem = meshes.add(Cylinder::new(1.0, 1.0));
    let note_materials =
        [Color::srgb(0.46, 0.94, 1.0), Color::srgb(0.99, 0.67, 0.91)].map(|color| {
            solid.add(StandardMaterial {
                base_color: color,
                emissive: color.to_linear() * 0.7,
                ..default()
            })
        });
    for i in 0..7 {
        let material = &note_materials[i % 2];
        let parent = commands
            .spawn((Effect::Note(i), Transform::default(), Visibility::default()))
            .id();
        let head = commands
            .spawn((
                NotShadowCaster,
                NotShadowReceiver,
                Mesh3d(sphere.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::new(0.075, 0.05, 0.025)),
            ))
            .id();
        commands.entity(parent).add_child(head);
        for (start, end, radius) in [
            (
                Vec3::new(0.065, 0.0, 0.0),
                Vec3::new(0.065, 0.25, 0.0),
                0.017,
            ),
            (
                Vec3::new(0.065, 0.25, 0.0),
                Vec3::new(0.18, 0.20, 0.0),
                0.02,
            ),
        ] {
            let delta = end - start;
            let part = commands
                .spawn((
                    NotShadowCaster,
                    NotShadowReceiver,
                    Mesh3d(stem.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation((start + end) * 0.5)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, delta.normalize()))
                        .with_scale(Vec3::new(radius, delta.length(), radius)),
                ))
                .id();
            commands.entity(parent).add_child(part);
        }
    }
}

fn bind_reef(
    mut commands: Commands,
    query: Query<
        (
            Entity,
            &CharacterSurface,
            &MeshMaterial3d<StandardMaterial>,
            &ChildOf,
        ),
        Added<CharacterSurface>,
    >,
    standard: Res<Assets<StandardMaterial>>,
    mut reef: ResMut<Assets<ReefMaterial>>,
    mut crystal: ResMut<Assets<CrystalMaterial>>,
    light_map: Res<crate::caustics::CausticsTexture>,
    preferences: Res<Preferences>,
    names: Query<&Name>,
) {
    for (e, surface, handle, parent) in &query {
        if surface.actor == Actor::Crystal
            && let Some(base) = standard.get(&handle.0)
        {
            let mut base = base.clone();
            base.cull_mode = None;
            base.double_sided = true;
            commands
                .entity(e)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(crystal.add(ExtendedMaterial {
                    base,
                    extension: CrystalExtension {
                        settings: Vec4::ZERO,
                    },
                })));
        }
        if surface.actor != Actor::Reef {
            continue;
        }
        if let Some(base) = standard.get(&handle.0) {
            let mut base = base.clone();
            if names
                .get(parent.parent())
                .is_ok_and(|name| name.as_str() == "Reef_Near_Left")
            {
                base.alpha_mode = AlphaMode::Blend;
            }
            commands
                .entity(e)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(reef.add(ExtendedMaterial {
                    base,
                    extension: ReefExtension {
                        caustics: Vec4::new(
                            if preferences.reduced_motion { 0.0 } else { 1.0 },
                            if preferences.quality == 0 { 2.4 } else { 3.2 },
                            0.0,
                            0.0,
                        ),
                        sabrina: Vec4::ZERO,
                        light_map: light_map.0.clone(),
                    },
                })));
        }
    }
}

/// Keep the nose tangent to the path through a loop. Roll around that
/// tangent to present the other flank without yawing away from the path.
fn fish_orientation(fish: &sim::FishEntity, roll: &mut f32, dt: f32) -> Quat {
    use std::f32::consts::{FRAC_PI_2, PI};
    let d = fish.motion.direction;
    // Near vertical, finish the previous bank. Small changes of direction
    // while dodging a neighbour should not start a succession of flips.
    let left = if d.x.abs() < 0.10 {
        *roll > FRAC_PI_2
    } else {
        d.x < 0.0
    };
    let target = if left { PI } else { 0.0 };
    if dt > 0.0 && fish.appearance.birth <= dt {
        *roll = target;
    } else {
        *roll += (target - *roll) * (1.0 - (-8.0 * dt).exp());
    }
    Quat::from_rotation_z(d.y.atan2(d.x)) * Quat::from_rotation_x(*roll)
}

fn actors(
    rendered: Res<Presentation>,
    ui: Res<SessionUi>,
    preferences: Res<Preferences>,
    time: Res<Time>,
    mut actors: Query<(
        Entity,
        &Actor,
        &mut ActorVisual,
        &mut Transform,
        &mut Visibility,
    )>,
    mut surfaces: Query<(&CharacterSurface, &mut MeshMaterial3d<StandardMaterial>)>,
    mut reading: Local<Option<Vec<(Entity, f32, Transform)>>>,
) {
    if ui.loaded && ui.screen.is_reading() {
        if reading.is_none() {
            *reading = Some(
                actors
                    .iter()
                    .filter(|(_, actor, _, _, _)| matches!(actor, Actor::Fish(_)))
                    .map(|(entity, _, view, transform, _)| (entity, view.fish_roll, *transform))
                    .collect(),
            );
        }
    } else if let Some(saved) = reading.take() {
        for (entity, roll, transform) in saved {
            if let Ok((_, _, mut view, mut root, _)) = actors.get_mut(entity) {
                view.fish_roll = roll;
                // Hidden pooled roots are not updated by the normal actor pass.
                *root = transform;
            }
        }
    }
    let dt = if ui.scene_paused() {
        0.0
    } else {
        time.delta_secs()
    };
    let t = rendered.0.session.time;
    let motion = if preferences.reduced_motion {
        0.15
    } else {
        1.0
    };
    for (_, actor, mut view, mut transform, mut visibility) in &mut actors {
        let mut show = true;
        let mut next = *transform;
        match *actor {
            Actor::Sabrina => {
                let s = &rendered.0.sabrina;
                next.translation = Vec3::new(
                    s.motion.pos.x,
                    s.motion.pos.y + 0.07 * (t * 1.8).sin() * motion,
                    0.5,
                );
                next.rotation = Quat::from_rotation_y(sim::sabrina_visual_yaw(s))
                    * Quat::from_rotation_z(sim::visual_pitch(s))
                    * Quat::from_rotation_x(s.maneuver.roll());
                let pulse = if s.vitality.invulnerable > 0.0 {
                    0.94 + 0.06 * (t * 5.0).sin()
                } else {
                    1.0
                };
                next.scale = Vec3::splat(pulse);
                if s.maneuver.passing() {
                    // Keep the entire swimmer visible to the depth buffer.
                    // Only the actual rock and columns should occlude her.
                    next.translation.z = sim::passage::depth(s);
                    next.scale *= sim::passage::scale(s);
                } else if let sim::moves::SwimMove::Dash(direction) = s.maneuver.kind {
                    let sweep = (s.maneuver.progress * std::f32::consts::PI).sin();
                    next.rotation *=
                        Quat::from_rotation_x(0.35 * sweep * motion * (direction.x + direction.y));
                }
                if ui.screen.is_reading() {
                    let pose = crate::presentation::reading_pose(t);
                    next.translation.z = pose.position.z;
                    // The camera is orthographic, so depth alone does not change apparent size.
                    next.scale = Vec3::splat(pose.scale);
                    next.rotation = if ui.screen == Screen::Credits && !preferences.reduced_motion {
                        pose.credits_rotation(t, s.swimming.yaw, s.swimming.pitch)
                    } else {
                        Quat::from_rotation_y(
                            sim::sabrina_visual_yaw(s) - pose.face * s.swimming.yaw.cos(),
                        ) * Quat::from_rotation_z(s.swimming.pitch)
                            * Quat::from_rotation_x(pose.bank * motion)
                    };
                }
            }
            Actor::Fish(i) => {
                let f = &rendered.0.fish[i];
                show = f.life.active || f.life.pop_time > 0.22;
                let size = f.appearance.size
                    * (0.3 + 0.7 * f.appearance.birth)
                    * if f.life.pop_time > 0.0 {
                        1.0 + (0.55 - f.life.pop_time) * 1.2
                    } else {
                        1.0
                    };
                next.translation = Vec3::new(f.motion.pos.x, f.motion.pos.y, f.appearance.depth);
                next.rotation = fish_orientation(f, &mut view.fish_roll, dt);
                next.scale = Vec3::splat(size);
            }
            Actor::Jelly(i) => {
                let j = &rendered.0.jelly[i];
                show = j.behaviour.state != sim::JellyState::Hidden;
                let s = sim::jelly_scale(j);
                let recoil =
                    ((j.behaviour.repel_flash / 0.65).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
                next.translation = Vec3::new(
                    j.motion.pos.x,
                    j.motion.pos.y + 0.10 * (t * 2.0 + j.behaviour.phase).sin() * motion,
                    0.2,
                );
                next.rotation =
                    Quat::from_rotation_z(0.035 * (t * 1.7 + j.behaviour.phase).sin() * motion);
                next.scale = Vec3::new(s * (1.0 + 0.12 * recoil), s * (1.0 - 0.15 * recoil), s);
            }
            Actor::Crystal => {
                let crystal = &rendered.0.crystal;
                let flying = matches!(
                    crystal.magic.state,
                    sim::Spell::Flying | sim::Spell::Returning
                );
                let charging = crystal.magic.state == sim::Spell::Charging;
                // Reading screens are a pure swim performance, without magic.
                show = !ui.screen.is_reading();
                next.translation = Vec3::new(
                    crystal.motion.pos.x,
                    crystal.motion.pos.y,
                    crystal.magic.depth,
                );
                next.scale = Vec3::splat(if flying { 0.85 } else { 0.72 })
                    * sim::passage::scale(&rendered.0.sabrina);
                let orbit = t
                    * 0.9
                    * if preferences.reduced_motion {
                        0.25
                    } else {
                        1.0
                    };
                next.rotation = if charging {
                    Quat::from_rotation_y(rendered.0.sabrina.swimming.yaw)
                        * Quat::from_rotation_z(rendered.0.sabrina.swimming.pitch - 0.65)
                } else {
                    Quat::from_euler(
                        EulerRot::YXZ,
                        0.35 * (orbit * 1.3).sin(),
                        0.12 * orbit.sin(),
                        if flying {
                            crystal.motion.direction.y.atan2(crystal.motion.direction.x) - 1.15
                        } else {
                            0.16 * (orbit * 2.0).sin()
                        },
                    )
                };
            }
            Actor::Reef => {}
        }
        if !ui.loaded && matches!(actor, Actor::Fish(_) | Actor::Jelly(_)) {
            show = true;
            next.translation = Vec3::new(0.0, 7.0, 0.0);
            next.scale = Vec3::ONE;
        }
        visibility.set_if_neq(if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        // Hidden pooled actors keep their last transform so their rigs are not
        // re-propagated every frame.
        if show {
            transform.set_if_neq(next);
        }
    }
    for (surface, mut handle) in &mut surfaces {
        let red = match surface.actor {
            Actor::Sabrina => {
                rendered.0.sabrina.vitality.hurt_flash > 0.0
                    || rendered.0.sabrina.vitality.stunned > 0.0
            }
            Actor::Fish(i) => rendered.0.fish[i].life.pop_time > 0.0,
            _ => false,
        };
        let desired = if red { &surface.hurt } else { &surface.normal };
        if handle.0 != *desired {
            handle.0 = desired.clone();
        }
    }
}

fn effects(
    rendered: Res<Presentation>,
    ui: Res<SessionUi>,
    preferences: Res<Preferences>,
    time: Res<Time>,
    mut trail: ResMut<Trail>,
    mut query: Query<
        (
            &Effect,
            &mut Transform,
            &mut Visibility,
            Option<&MeshMaterial3d<WaterMaterial>>,
        ),
        Without<crate::particles::ParticleEmitter>,
    >,
    mut water: ResMut<Assets<WaterMaterial>>,
    mut reading: Local<Option<Trail>>,
) {
    if ui.loaded && ui.screen.is_reading() {
        if reading.is_none() {
            *reading = Some(trail.clone());
        }
    } else if let Some(saved) = reading.take() {
        *trail = saved;
    }
    let t = rendered.0.session.time;
    let dt = if ui.scene_paused() {
        0.0
    } else {
        time.delta_secs()
    };
    let motion = if preferences.reduced_motion {
        0.15
    } else {
        1.0
    };
    let s = &rendered.0.sabrina;
    let crystal = &rendered.0.crystal;
    let cp = Vec3::new(
        crystal.motion.pos.x,
        crystal.motion.pos.y,
        crystal.magic.depth,
    );
    let flying = matches!(
        crystal.magic.state,
        sim::Spell::Flying | sim::Spell::Returning
    );
    let resting = crystal.magic.state == sim::Spell::Resting;
    let burst = crystal.magic.state == sim::Spell::Burst;
    let charging = crystal.magic.state == sim::Spell::Charging;
    let ready = s.cooldown <= 0.0 && !ui.screen.is_reading() && !s.maneuver.passing();
    if flying {
        if !trail.flying {
            trail.points.fill(cp);
            trail.previous = cp;
            trail.time = 0.0;
        }
        trail.time += dt;
        while trail.time >= 1.0 / 60.0 {
            trail.time -= 1.0 / 60.0;
            for i in (1..24).rev() {
                trail.points[i] = trail.points[i - 1];
            }
            trail.points[0] = trail.previous.lerp(
                cp,
                if dt > 0.0 {
                    (1.0 - trail.time / dt).clamp(0.0, 1.0)
                } else {
                    1.0
                },
            );
        }
    }
    trail.flying = flying;
    trail.previous = cp;
    for (effect, mut transform, mut visibility, handle) in &mut query {
        let mut show = true;
        let mut amount = 1.0;
        let mut next = *transform;
        match *effect {
            Effect::Backdrop => {
                next.translation.z = if ui.screen.is_reading() {
                    crate::presentation::READING_BACKDROP_Z
                } else {
                    -25.0
                };
            }
            Effect::Shaft(i) => {
                show = preferences.quality > 0 && i < if preferences.quality == 1 { 4 } else { 6 };
                next.rotation = Quat::from_rotation_z(
                    (-17.0 + 4.0 * (ui.elapsed * 0.15 + i as f32 * 0.5).sin() * motion)
                        .to_radians(),
                );
            }
            Effect::Distant(i) => {
                let speed = if i < 4 {
                    0.42
                } else {
                    0.65 + 0.06 * (i % 4) as f32
                };
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                next.translation = Vec3::new(
                    ((t * speed + i as f32 * 7.13) % 54.0 - 27.0) * side,
                    8.0 + (i % 5) as f32 * 1.7 + 0.55 * (t * 0.14 + i as f32).sin(),
                    if ui.screen.is_reading() {
                        crate::presentation::READING_SILHOUETTES_Z
                    } else {
                        -18.0
                    } - (i % 3) as f32,
                );
                let size = if i < 4 {
                    7.0 + i as f32 * 0.65
                } else {
                    1.2 + 0.35 * (i % 4) as f32
                };
                next.scale = Vec3::new(size * side, size * 0.65, 1.0);
            }
            Effect::Wave => {
                let wave = &s.wave;
                show = wave.active || wave.charging;
                let travel = (wave.time * 8.0 * wave.scale).min(sim::WAVE_REACH * wave.scale);
                let wave_position = wave.origin + wave.direction * travel;
                next.translation = Vec3::new(wave_position.x, wave_position.y, 1.6);
                next.rotation = Quat::from_rotation_z(wave.direction.y.atan2(wave.direction.x));
                next.scale = Vec3::new(
                    1.2 * wave.scale,
                    2.0 * (0.65 * wave.scale + 0.38 * travel),
                    1.0,
                );
                amount = wave.time / 0.75;
                if wave.charging {
                    let progress = (wave.charge_time / sim::WAVE_CHARGE_SECONDS).clamp(0.0, 1.0);
                    let palm = sim::sabrina_palm(s);
                    let position = palm.offset + wave.direction * (0.25 + progress * 0.35);
                    next.translation = Vec3::new(position.x, position.y, palm.depth + 0.1);
                    next.scale = Vec3::new(0.65 + progress * 2.0, 0.65 + progress * 2.0, 1.0);
                    next.rotation = Quat::IDENTITY;
                    amount = -1.0 - progress;
                }
            }
            Effect::Song(i) => {
                show = s.song.active && s.song.strength > 0.05;
                let f = (t * 0.40 * motion + i as f32 / 3.0) % 1.0;
                let size = if i == 0 { 1.0 } else { 0.2 + f * 0.8 } * sim::song_radius(&rendered.0);
                next.translation = Vec3::new(s.motion.pos.x, s.motion.pos.y, -0.2);
                next.scale = Vec3::new(size * 2.0, size * 2.0, 1.0);
                amount = if i == 0 {
                    0.16
                } else {
                    0.32 * (f * std::f32::consts::PI).sin()
                } * s.song.strength;
            }
            Effect::Glow => {
                show = !burst && (!resting || ready);
                next.translation = cp - Vec3::Z * 0.15;
                next.scale = Vec3::new(2.4, 2.4, 1.0);
            }
            Effect::Wake => {
                show = flying;
                next.translation = cp
                    - Vec3::new(crystal.motion.direction.x, crystal.motion.direction.y, 0.0) * 1.65;
                next.rotation = Quat::from_rotation_z(
                    crystal.motion.direction.y.atan2(crystal.motion.direction.x),
                );
                next.scale = Vec3::new(3.8, 1.35, 1.0);
                amount = (crystal.magic.time * 5.0).min(1.0);
            }
            Effect::Shield(i) => {
                let f = &rendered.0.fish[i];
                show = f.life.active && f.rescue.shield > 0.0;
                next.translation =
                    Vec3::new(f.motion.pos.x, f.motion.pos.y, f.appearance.depth + 0.8);
                next.scale = Vec3::new(2.2, 1.8, 1.0) * f.appearance.size;
                amount = f.rescue.shield.min(1.0);
            }
            Effect::JellyHealth(i) => {
                let jellyfish = &rendered.0.jelly[i];
                show = matches!(
                    jellyfish.behaviour.state,
                    sim::JellyState::Arriving | sim::JellyState::Hungry
                );
                let scale = sim::jelly_scale(jellyfish);
                next.translation = Vec3::new(
                    jellyfish.motion.pos.x,
                    jellyfish.motion.pos.y + 1.7 * scale,
                    2.0,
                );
                next.scale = Vec3::new(2.1 * scale, 0.16, 1.0);
                amount = jellyfish.behaviour.health / 100.0;
            }
            Effect::JellyBubble(i) => {
                let jellyfish = &rendered.0.jelly[i];
                show = jellyfish.behaviour.bubble > 0.0
                    && matches!(
                        jellyfish.behaviour.state,
                        sim::JellyState::Arriving | sim::JellyState::Hungry
                    );
                next.translation =
                    Vec3::new(jellyfish.motion.pos.x, jellyfish.motion.pos.y - 0.4, 1.8);
                next.scale = Vec3::new(3.5, 4.2, 1.0) * sim::jelly_scale(jellyfish);
                amount = jellyfish.behaviour.bubble.min(1.0);
            }
            Effect::Trail(i) => {
                show = flying || (resting && ready);
                next.translation = if resting {
                    let o = sim::crystal_orbit(&rendered.0, i as f32 * 0.05);
                    Vec3::new(
                        s.motion.pos.x + o.offset.x,
                        s.motion.pos.y + o.offset.y,
                        o.depth,
                    )
                } else {
                    let fraction = (trail.time * 60.0).clamp(0.0, 1.0);
                    if i == 0 {
                        trail.points[0].lerp(cp, fraction)
                    } else {
                        trail.points[i].lerp(trail.points[i - 1], fraction)
                    }
                };
                next.scale =
                    Vec3::splat(if flying { 0.075 } else { 0.028 } * (1.0 - i as f32 / 24.0));
            }
            Effect::Spark | Effect::Pop(_) | Effect::Plankton => continue,
            Effect::Note(i) => {
                show = s.song.active && s.song.strength > 0.05;
                let progress = (t * 0.28 + i as f32 / 7.0) % 1.0;
                let a = i as f32 * 2.4 + t * 0.30;
                next.translation = Vec3::new(
                    s.motion.pos.x
                        + a.sin() * (0.2 + progress * 0.45) * sim::song_radius(&rendered.0),
                    s.motion.pos.y + 0.35 + progress * sim::song_radius(&rendered.0) * 0.65,
                    1.2,
                );
                next.scale = Vec3::splat((progress * std::f32::consts::PI).sin() * s.song.strength);
                next.rotation = Quat::from_rotation_z(a.sin() * 0.2);
            }
            Effect::Burst => {
                show = charging || (burst && crystal.magic.time < 0.35);
                let r = if burst {
                    1.0 + crystal.magic.time * 6.0
                } else {
                    0.8 + crystal.magic.time
                };
                next.translation = cp;
                next.scale = Vec3::new(r * 2.0, r * 2.0, 1.0);
                amount = if burst {
                    0.5 * (1.0 - crystal.magic.time / 0.35).max(0.0)
                } else {
                    0.5
                };
            }
        }
        if !ui.loaded && !show {
            show = true;
            if !matches!(effect, Effect::Shaft(_)) {
                next.translation = Vec3::new(0.0, 7.0, 1.0);
            }
            if matches!(effect, Effect::Note(_)) {
                next.scale = Vec3::ONE;
            }
        }
        visibility.set_if_neq(if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        // Hidden or unchanged effects must not mark transforms or materials
        // changed: every changed material is re-uploaded and rebound.
        if !show {
            continue;
        }
        transform.set_if_neq(next);
        let Some(handle) = handle else { continue };
        let Some(current) = water.get(&handle.0) else {
            continue;
        };
        let mut params = current.params;
        if uses_clock(params.clock.y) {
            params.clock.x = t * if preferences.reduced_motion {
                0.15
            } else {
                1.0
            };
        }
        params.clock.w = amount;
        if params != current.params
            && let Some(mut m) = water.get_mut(&handle.0)
        {
            m.params = params;
        }
    }
}

/// Effect kinds whose `water.wesl` branch reads `clock.x`; the rest stay static.
fn uses_clock(kind: f32) -> bool {
    matches!(kind as i32, 0 | 1 | 3 | 7)
}
// Preserve total sunlight while giving shadows readable contrast.

fn sunlight_weight(shadow_layer: bool, quality: u8) -> f32 {
    let shadow = if quality == 2 { 0.85 } else { 0.65 };
    if shadow_layer { shadow } else { 1.0 - shadow }
}

fn quality_msaa(quality: u8) -> Msaa {
    if quality == 2 {
        Msaa::Sample4
    } else {
        Msaa::Off
    }
}

fn quality_shadow_map_size(quality: u8) -> usize {
    if quality == 2 { 2048 } else { 1024 }
}

fn lighting(
    preferences: Res<Preferences>,
    ui: Res<SessionUi>,
    rendered: Res<Presentation>,
    mut sun: Query<(&Sun, &mut DirectionalLight, &mut Transform)>,
    options: Res<Options>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut cameras: Query<(&mut Fxaa, &mut Msaa), With<Camera3d>>,
    mut reef: ResMut<Assets<ReefMaterial>>,
    mut updates: Local<Vec<(AssetId<ReefMaterial>, Vec4, Vec4)>>,
) {
    let motion = if preferences.reduced_motion {
        0.15
    } else {
        1.0
    };
    let size = quality_shadow_map_size(preferences.quality);
    if shadow_map.size != size {
        shadow_map.size = size;
    }
    for (layer, mut light, mut transform) in &mut sun {
        light.illuminance = 4800.0
            * sunlight_weight(layer.shadow_layer, preferences.quality)
            * (1.0
                + (0.06 * (ui.elapsed * 0.27).sin() + 0.03 * (ui.elapsed * 0.61).sin()) * motion);
        light.shadow_maps_enabled = layer.shadow_layer && preferences.quality > 0;
        transform.rotation = Quat::from_euler(
            EulerRot::YXZ,
            (-25.0 + 7.0 * (ui.elapsed * 0.09).sin() * motion).to_radians(),
            (-38.0 + 5.0 * (ui.elapsed * 0.11).sin() * motion).to_radians(),
            -20_f32.to_radians(),
        );
    }
    for (mut fxaa, mut msaa) in &mut cameras {
        let probe_fxaa = options.capture.is_some() && options.capture_fxaa;
        let enabled = preferences.quality == 1 || (preferences.quality > 0 && probe_fxaa);
        let samples = if probe_fxaa {
            Msaa::Off
        } else {
            quality_msaa(preferences.quality)
        };
        if *msaa != samples {
            *msaa = samples;
        }

        if fxaa.enabled != enabled {
            fxaa.enabled = enabled;
        }
    }
    updates.clear();
    updates.extend(reef.iter().filter_map(|(id, m)| {
        let reveal = m.base.alpha_mode == AlphaMode::Blend;
        let position = if reveal {
            rendered.0.sabrina.motion.pos
        } else {
            sim::v(0.0, 0.0)
        };
        let sabrina = Vec4::new(
            position.x,
            position.y,
            0.0,
            // Reading screens choreograph real reef occlusion instead.
            if ui.started
                && reveal
                && !rendered.0.sabrina.maneuver.passing()
                && !ui.screen.is_reading()
                && options.capture.as_deref() != Some("occlusion-solid")
            {
                1.0
            } else {
                0.0
            },
        );
        let caustics = Vec4::new(
            if preferences.reduced_motion { 0.0 } else { 1.0 },
            if preferences.quality == 0 { 2.4 } else { 3.2 },
            0.0,
            0.0,
        );
        (sabrina != m.extension.sabrina || caustics != m.extension.caustics)
            .then_some((id, sabrina, caustics))
    }));
    for (id, sabrina, caustics) in updates.drain(..) {
        let mut material = reef.get_mut(id).unwrap();
        material.extension.sabrina = sabrina;
        material.extension.caustics = caustics;
    }
}

fn capture(
    mut commands: Commands,
    options: Res<Options>,
    ui: Res<SessionUi>,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut taken: Local<bool>,
    mut frame_capture_elapsed: Local<f32>,
    mut frame_capture_index: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
    mut frame_times: Local<Vec<f32>>,
    real_time: Res<Time<Real>>,
) {
    let Some(kind) = &options.capture else { return };
    if !ui.loaded {
        return;
    }
    *elapsed += time.delta_secs();
    if !*taken && let Some(directory) = &options.capture_frames {
        *frame_capture_elapsed += time.delta_secs();
        if *frame_capture_elapsed >= 1.0 / 15.0 {
            *frame_capture_elapsed %= 1.0 / 15.0;
            let path = directory.join(format!("frame-{:04}.png", *frame_capture_index));
            *frame_capture_index += 1;
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    let deadline = if options.school || kind == "demo" || kind == "pose-stroke" {
        20.0
    } else if kind == "pose-face-sing" && options.capture_frames.is_some() {
        crate::assets::SONG_LOOP
    } else if kind == "pose-idle" && options.capture_frames.is_some() {
        // Include a full crystal orbit after the idle animation settles.
        8.0
    } else if ui.screen == Screen::Credits && options.capture_frames.is_some() {
        crate::presentation::READING_LOOP + 0.5
    } else if ui.screen == Screen::Credits {
        crate::presentation::READING_STILL
    } else {
        4.0
    };
    if *elapsed > if options.school { 5.0 } else { 1.0 } && !*taken {
        frame_times.push(real_time.delta_secs() * 1000.0);
    }
    if *elapsed > deadline && !*taken {
        if !frame_times.is_empty() {
            frame_times.sort_by(f32::total_cmp);
            let percentile = |p: f32| frame_times[((frame_times.len() - 1) as f32 * p) as usize];
            let mean = frame_times.iter().sum::<f32>() / frame_times.len() as f32;
            println!(
                "FRAME PACING {kind}: mean {mean:.2} ms, p50 {:.2}, p95 {:.2}, p99 {:.2}, max {:.2}; {}/{} frames over 25 ms",
                percentile(0.5),
                percentile(0.95),
                percentile(0.99),
                frame_times.last().unwrap(),
                frame_times.iter().filter(|&&t| t > 25.0).count(),
                frame_times.len()
            );
        }
        for diagnostic in diagnostics.iter() {
            if diagnostic.path().as_str().starts_with("render/") {
                println!("RENDER {}: {:?}", diagnostic.path(), diagnostic.average());
            }
        }
        *taken = true;
        if let Some(fps) = diagnostics
            .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|d| d.average())
        {
            println!("CAPTURE {kind}: recent mean {fps:.1} FPS");
        }
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(
                std::env::temp_dir().join(format!("sabrina-bevy-{kind}.png")),
            ));
    }
    if *elapsed > deadline + 2.0 {
        exit.write(AppExit::Success);
    }
}

fn crystal_light(
    rendered: Res<Presentation>,
    ui: Res<SessionUi>,
    mut lights: Query<(&mut PointLight, &mut Transform), With<MagicLight>>,
    mut materials: ResMut<Assets<CrystalMaterial>>,
    mut changed_materials: Local<Vec<AssetId<CrystalMaterial>>>,
) {
    let crystal = &rendered.0.crystal;
    let charging = crystal.magic.state == sim::Spell::Charging;
    let burst = crystal.magic.state == sim::Spell::Burst;
    let ready = rendered.0.sabrina.cooldown <= 0.0
        && !ui.screen.is_reading()
        && !rendered.0.sabrina.maneuver.passing();
    for (mut light, mut t) in &mut lights {
        let translation = Vec3::new(
            crystal.motion.pos.x,
            crystal.motion.pos.y,
            crystal.magic.depth + 0.6,
        );
        if t.translation != translation {
            t.translation = translation;
        }
        let intensity = 180.0
            * if charging {
                1.4
            } else if burst {
                0.8
            } else if ready
                || matches!(
                    crystal.magic.state,
                    sim::Spell::Flying | sim::Spell::Returning
                )
            {
                0.45
            } else {
                0.0
            };
        if light.intensity != intensity {
            light.intensity = intensity;
        }
    }
    let settings = Vec4::new(
        rendered.0.session.time,
        if charging {
            (crystal.magic.time / 1.1).min(1.0)
        } else {
            0.0
        },
        0.0,
        0.0,
    );
    changed_materials.clear();
    changed_materials.extend(
        materials
            .iter()
            .filter(|(_, material)| material.extension.settings != settings)
            .map(|(id, _)| id),
    );
    for id in changed_materials.iter() {
        materials.get_mut(*id).unwrap().extension.settings = settings;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looping_fish_follow_the_path_through_both_vertical_turns() {
        let mut fish = sim::FishEntity::default();
        fish.appearance.birth = 1.0;
        let mut roll = 0.0;
        let mut last = Quat::IDENTITY;
        for degree in 0..=360 {
            let (y, x) = (degree as f32).to_radians().sin_cos();
            fish.motion.direction = sim::v(x, y);
            let rotation = fish_orientation(&fish, &mut roll, 1.0 / 60.0);
            assert!((rotation * Vec3::X).distance(Vec3::new(x, y, 0.0)) < 1e-5);
            assert!(last.angle_between(rotation) < 0.42);
            if degree % 180 == 0 {
                assert!((rotation * Vec3::Y).y > 0.999);
            }
            last = rotation;
        }
    }

    #[test]
    fn reading_restores_fish_roots_and_flying_crystal_trails() {
        use crate::{
            app::Simulation,
            presentation::{Previous, prepare},
        };

        for reduced_motion in [false, true] {
            for spell in [sim::Spell::Flying, sim::Spell::Returning] {
                let preferences = Preferences {
                    reduced_motion,
                    ..default()
                };
                let mut world = sim::World::default();
                sim::reset(&mut world, 27, preferences.simulation(false));
                world.session.time = 123.0;
                world.fish[0].life.active = true;
                world.fish[1].life.active = false;
                world.fish[1].life.pop_time = 0.0;
                world.crystal.magic.state = spell;
                world.crystal.motion.pos = sim::v(4.0, 8.0);
                let cp = Vec3::new(4.0, 8.0, world.crystal.magic.depth);
                let mut previous = world.clone();
                previous.session.time -= 1.0 / 60.0;
                let mut app = App::new();
                app.insert_resource(Simulation(world.clone()))
                    .insert_resource(Presentation(world))
                    .insert_resource(Previous(Some(previous)))
                    .insert_resource(preferences)
                    .init_resource::<Time>()
                    .insert_resource(Time::<Fixed>::from_hz(60.0))
                    .init_resource::<Assets<WaterMaterial>>()
                    .insert_resource(SessionUi {
                        loaded: true,
                        screen: Screen::Pause,
                        return_to: Screen::Pause,
                        ..default()
                    })
                    .insert_resource(Trail {
                        points: std::array::from_fn(|i| cp - Vec3::X * i as f32 * 0.1),
                        previous: cp,
                        time: 0.007,
                        flying: true,
                    })
                    .add_systems(Update, (prepare, actors, effects).chain());
                let fish: Vec<_> = (0..2)
                    .map(|i| {
                        app.world_mut()
                            .spawn((
                                Actor::Fish(i),
                                ActorVisual {
                                    model: None,
                                    variant: 0,
                                    fish_roll: 1.2 + i as f32,
                                },
                                Transform::from_rotation(Quat::from_rotation_y(0.7)),
                                Visibility::default(),
                            ))
                            .id()
                    })
                    .collect();
                let trail_entities: Vec<_> = (0..24)
                    .map(|i| {
                        app.world_mut()
                            .spawn((
                                Effect::Trail(i),
                                Transform::default(),
                                Visibility::default(),
                            ))
                            .id()
                    })
                    .collect();
                app.update();
                let saved_fish: Vec<_> = fish
                    .iter()
                    .map(|&entity| {
                        (
                            entity,
                            app.world().get::<ActorVisual>(entity).unwrap().fish_roll,
                            *app.world().get::<Transform>(entity).unwrap(),
                            *app.world().get::<Visibility>(entity).unwrap(),
                        )
                    })
                    .collect();
                let saved_trail = app.world().resource::<Trail>().points;
                let saved_transforms: Vec<_> = trail_entities
                    .iter()
                    .map(|&entity| *app.world().get::<Transform>(entity).unwrap())
                    .collect();
                // Reopening must take a fresh snapshot; switching pages must not.
                for pages in [
                    [Screen::Credits, Screen::Help],
                    [Screen::Help, Screen::Credits],
                ] {
                    for page in pages {
                        app.world_mut().resource_mut::<SessionUi>().screen = page;
                        for _ in 0..90 {
                            app.world_mut()
                                .resource_mut::<Time>()
                                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
                            app.update();
                        }
                    }
                    assert_ne!(
                        app.world().get::<ActorVisual>(fish[0]).unwrap().fish_roll,
                        saved_fish[0].1
                    );
                    assert!(!app.world().resource::<Trail>().flying);
                    app.world_mut().resource_mut::<SessionUi>().screen = Screen::Pause;
                    for _ in 0..3 {
                        app.update();
                        for &(entity, roll, transform, visibility) in &saved_fish {
                            assert_eq!(
                                app.world().get::<ActorVisual>(entity).unwrap().fish_roll,
                                roll
                            );
                            assert_eq!(*app.world().get::<Transform>(entity).unwrap(), transform);
                            assert_eq!(*app.world().get::<Visibility>(entity).unwrap(), visibility);
                        }
                        let trail = app.world().resource::<Trail>();
                        assert_eq!(trail.points, saved_trail);
                        assert_eq!(trail.previous, cp);
                        assert_eq!(trail.time, 0.007);
                        assert!(trail.flying);
                        for (&entity, transform) in trail_entities.iter().zip(&saved_transforms) {
                            assert_eq!(app.world().get::<Transform>(entity).unwrap(), transform);
                        }
                    }
                }
                app.world_mut().resource_mut::<SessionUi>().screen = Screen::Playing;
                app.update();
                assert_ne!(app.world().resource::<Trail>().points, saved_trail);
                assert_ne!(
                    app.world().get::<ActorVisual>(fish[0]).unwrap().fish_roll,
                    saved_fish[0].1
                );
            }
        }
    }

    #[test]
    fn frozen_crystal_does_not_dirty_lights_transforms_or_materials() {
        #[derive(Resource, Default)]
        struct Changes(usize);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<CrystalMaterial>()
            .init_resource::<Presentation>()
            .init_resource::<SessionUi>()
            .init_resource::<Changes>()
            .add_systems(Update, crystal_light)
            .add_systems(
                PostUpdate,
                |lights: Query<
                    Entity,
                    (
                        With<MagicLight>,
                        Or<(Changed<Transform>, Changed<PointLight>)>,
                    ),
                >,
                 mut changes: ResMut<Changes>| {
                    changes.0 = lights.iter().count();
                },
            );
        app.world_mut()
            .spawn((MagicLight, PointLight::default(), Transform::default()));
        let material = app
            .world_mut()
            .resource_mut::<Assets<CrystalMaterial>>()
            .add(CrystalMaterial {
                base: StandardMaterial::default(),
                extension: CrystalExtension {
                    settings: Vec4::splat(-1.0),
                },
            });
        app.update();
        let mut events =
            bevy::ecs::message::MessageCursor::<AssetEvent<CrystalMaterial>>::default();
        events
            .read(
                app.world()
                    .resource::<Messages<AssetEvent<CrystalMaterial>>>(),
            )
            .for_each(drop);
        for _ in 0..3 {
            app.update();
            assert_eq!(app.world().resource::<Changes>().0, 0);
            assert!(
                !events
                    .read(
                        app.world()
                            .resource::<Messages<AssetEvent<CrystalMaterial>>>()
                    )
                    .any(|event| matches!(event, AssetEvent::Modified { .. }))
            );
        }
        {
            let mut rendered = app.world_mut().resource_mut::<Presentation>();
            rendered.0.session.time = 1.0;
            rendered.0.crystal.magic.state = sim::Spell::Charging;
            rendered.0.crystal.magic.time = 0.55;
            rendered.0.crystal.motion.pos.x += 1.0;
        }
        app.update();
        assert_eq!(app.world().resource::<Changes>().0, 1);
        assert_eq!(
            app.world()
                .resource::<Assets<CrystalMaterial>>()
                .get(&material)
                .unwrap()
                .extension
                .settings,
            Vec4::new(1.0, 0.5, 0.0, 0.0)
        );
        let new_material = app
            .world_mut()
            .resource_mut::<Assets<CrystalMaterial>>()
            .add(CrystalMaterial {
                base: StandardMaterial::default(),
                extension: CrystalExtension {
                    settings: Vec4::ZERO,
                },
            });
        app.update();
        assert_eq!(app.world().resource::<Changes>().0, 0);
        assert_eq!(
            app.world()
                .resource::<Assets<CrystalMaterial>>()
                .get(&new_material)
                .unwrap()
                .extension
                .settings,
            Vec4::new(1.0, 0.5, 0.0, 0.0),
            "New materials must initialize even while presentation time is frozen"
        );
    }

    #[test]
    fn fog_leaves_gameplay_clear_and_builds_only_in_the_background() {
        let fog = background_fog();
        let FogFalloff::Linear { start, end } = fog.falloff else {
            panic!("Background haze must have a clear foreground cutoff");
        };
        let camera = Vec3::new(0.0, 9.2, 36.0);
        let amount =
            |position: Vec3| ((position.distance(camera) - start) / (end - start)).clamp(0.0, 1.0);
        for x in [-20.0, 0.0, 20.0] {
            for y in [0.0, 9.2, 19.5] {
                for z in [-3.0, 0.0, 3.0] {
                    assert_eq!(amount(Vec3::new(x, y, z)), 0.0);
                }
            }
        }
        let middle = amount(Vec3::new(0.0, 9.2, -20.0));
        let distant = amount(Vec3::new(0.0, 9.2, -30.0));
        assert!((0.3..0.4).contains(&middle));
        assert!(distant > middle && distant < 1.0);
        assert_eq!(amount(Vec3::new(0.0, 9.2, -40.0)), 1.0);
    }

    #[test]
    fn warmup_preserves_effect_layout_after_loading_and_quality_changes() {
        fn scene(loaded: bool) -> (App, Vec<Entity>) {
            let mut app = App::new();
            app.init_resource::<Presentation>()
                .init_resource::<Preferences>()
                .init_resource::<Time>()
                .init_resource::<Assets<WaterMaterial>>()
                .insert_resource(SessionUi {
                    loaded,
                    ..default()
                })
                .insert_resource(Trail {
                    points: [Vec3::ZERO; 24],
                    previous: Vec3::ZERO,
                    time: 0.0,
                    flying: false,
                })
                .add_systems(Update, effects);
            let entities = [
                Effect::Backdrop,
                Effect::Shaft(0),
                Effect::Shaft(5),
                Effect::Distant(0),
                Effect::Glow,
                Effect::Trail(0),
            ]
            .into_iter()
            .map(|effect| {
                app.world_mut()
                    .spawn((
                        effect,
                        Transform::from_xyz(1.0, 2.0, 3.0).with_scale(Vec3::splat(0.05)),
                        Visibility::default(),
                    ))
                    .id()
            })
            .collect();
            (app, entities)
        }
        let (mut baseline, original) = scene(true);
        let (mut warmed, entities) = scene(false);
        warmed.update();
        warmed.world_mut().resource_mut::<SessionUi>().loaded = true;
        baseline.update();
        warmed.update();
        baseline.world_mut().resource_mut::<Preferences>().quality = 2;
        warmed.world_mut().resource_mut::<Preferences>().quality = 2;
        baseline.update();
        warmed.update();
        for (expected, actual) in original.into_iter().zip(entities) {
            assert_eq!(
                baseline.world().get::<Transform>(expected),
                warmed.world().get::<Transform>(actual),
            );
            assert_eq!(
                baseline.world().get::<Visibility>(expected),
                warmed.world().get::<Visibility>(actual),
            );
        }
    }

    #[test]
    fn swimming_updates_only_the_foreground_reveal_material() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<ReefMaterial>()
            .init_resource::<Preferences>()
            .init_resource::<SessionUi>()
            .init_resource::<Presentation>()
            .init_resource::<Options>()
            .init_resource::<DirectionalLightShadowMap>()
            .add_systems(Update, lighting);
        let material = |alpha_mode| ExtendedMaterial {
            base: StandardMaterial {
                alpha_mode,
                ..default()
            },
            extension: ReefExtension {
                caustics: Vec4::new(1.0, 3.2, 0.0, 0.0),
                sabrina: Vec4::ZERO,
                light_map: default(),
            },
        };
        let opaque = app
            .world_mut()
            .resource_mut::<Assets<ReefMaterial>>()
            .add(material(AlphaMode::Opaque));
        let foreground = app
            .world_mut()
            .resource_mut::<Assets<ReefMaterial>>()
            .add(material(AlphaMode::Blend));
        app.world_mut().resource_mut::<SessionUi>().started = true;
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<Messages<AssetEvent<ReefMaterial>>>()
            .clear();
        app.world_mut()
            .resource_mut::<Presentation>()
            .0
            .sabrina
            .motion
            .pos = sim::v(4.0, 8.0);
        app.update();
        app.update();
        let materials = app.world().resource::<Assets<ReefMaterial>>();
        assert_eq!(
            materials.get(&opaque).unwrap().extension.sabrina,
            Vec4::ZERO
        );
        assert_eq!(
            materials.get(&foreground).unwrap().extension.sabrina,
            Vec4::new(4.0, 8.0, 0.0, 1.0)
        );
        let events = app.world().resource::<Messages<AssetEvent<ReefMaterial>>>();
        assert!(
            !events
                .iter_current_update_messages()
                .any(|event| matches!(event, AssetEvent::Modified { id } if *id == opaque.id()))
        );
    }

    #[test]
    fn graphics_tiers_have_distinct_aa_and_shadow_budgets() {
        assert_eq!(quality_msaa(0), Msaa::Off);
        assert_eq!(quality_msaa(1), Msaa::Off);
        assert_eq!(quality_msaa(2), Msaa::Sample4);
        assert_eq!(sunlight_weight(true, 1), 0.65);
        assert_eq!(sunlight_weight(true, 2), 0.85);
        assert_eq!(quality_shadow_map_size(1), 1024);
        assert_eq!(quality_shadow_map_size(2), 2048);
        for quality in 0..=2 {
            assert_eq!(
                sunlight_weight(true, quality) + sunlight_weight(false, quality),
                1.0
            );
        }
    }

    #[test]
    fn graphics_tiers_apply_at_startup_and_when_switching_live() {
        use bevy::ecs::system::RunSystemOnce;

        for initial in 0..=2 {
            let mut app = App::new();
            app.init_resource::<Assets<Mesh>>()
                .init_resource::<Assets<WaterMaterial>>()
                .init_resource::<Assets<StandardMaterial>>()
                .init_resource::<Assets<ReefMaterial>>()
                .init_resource::<SessionUi>()
                .init_resource::<Presentation>()
                .insert_resource(Preferences {
                    quality: initial,
                    ..default()
                })
                .init_resource::<Options>()
                .add_systems(Startup, setup);
            app.update();
            for (step, quality) in [initial, 2, 0, 1].into_iter().enumerate() {
                app.world_mut().resource_mut::<Preferences>().quality = quality;
                if step > 0 {
                    app.world_mut().run_system_once(lighting).unwrap();
                }
                let world = app.world_mut();
                for (msaa, fxaa) in world.query::<(&Msaa, &Fxaa)>().iter(world) {
                    assert_eq!(*msaa, quality_msaa(quality));
                    assert_eq!(fxaa.enabled, quality == 1);
                }
                assert_eq!(
                    world.resource::<DirectionalLightShadowMap>().size,
                    quality_shadow_map_size(quality)
                );
                let mut casters = 0;
                for (sun, light) in world.query::<(&Sun, &DirectionalLight)>().iter(world) {
                    assert_eq!(light.shadow_maps_enabled, sun.shadow_layer && quality > 0);
                    casters += usize::from(light.shadow_maps_enabled);
                }
                assert_eq!(casters, usize::from(quality > 0));
            }
        }
    }

    #[test]
    fn stage_lights_are_neutral_and_there_is_no_colored_water_overlay() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<WaterMaterial>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Preferences>()
            .init_resource::<Options>()
            .add_systems(Startup, setup);
        app.update();
        assert_eq!(
            app.world().resource::<GlobalAmbientLight>().color,
            Color::WHITE
        );
        for light in app
            .world_mut()
            .query::<&DirectionalLight>()
            .iter(app.world())
        {
            assert_eq!(light.color, Color::WHITE);
        }
        for light in app.world_mut().query::<&PointLight>().iter(app.world()) {
            assert_eq!(light.color, Color::WHITE);
        }
        assert!(
            app.world()
                .resource::<Assets<WaterMaterial>>()
                .iter()
                .all(|(_, material)| material.params.clock.y != 2.0)
        );
    }
}
