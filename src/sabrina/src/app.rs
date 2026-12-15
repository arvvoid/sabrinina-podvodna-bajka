// Copyright (c) 2026 Luka Dežulović
// SPDX-License-Identifier: Apache-2.0
//! Session transitions and the handoff from per-frame input to fixed-step rules.
use crate::settings::Preferences;
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{MonitorSelection, PrimaryWindow, WindowMode},
};
use reef_sim as sim;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderBackend {
    Dx12,
    Vulkan,
    Metal,
    OpenGl,
}

impl RenderBackend {
    pub fn from_flag(argument: &str) -> Option<Self> {
        match argument {
            "--dx12" => Some(Self::Dx12),
            "--vulkan" => Some(Self::Vulkan),
            "--metal" => Some(Self::Metal),
            "--opengl" => Some(Self::OpenGl),
            _ => None,
        }
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::Dx12 => "--dx12",
            Self::Vulkan => "--vulkan",
            Self::Metal => "--metal",
            Self::OpenGl => "--opengl",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSystem {
    X11,
    Wayland,
}

impl WindowSystem {
    fn from_flag(argument: &str) -> Option<Self> {
        match argument {
            "--x11" | "--X11" => Some(Self::X11),
            "--wayland" | "--Wayland" => Some(Self::Wayland),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X11 => "X11",
            Self::Wayland => "Wayland",
        }
    }
}

#[derive(Resource, Default)]
pub struct Options {
    pub capture: Option<String>,
    pub capture_frames: Option<std::path::PathBuf>,
    pub school: bool,
    pub verify: bool,
    pub fullhd: bool,
    pub capture_fxaa: bool,
    pub direct_draw: bool,
    pub backend: Option<RenderBackend>,
    pub wgi: bool,
    pub window_system: Option<WindowSystem>,
    pub window_system_conflict: bool,
}

impl Options {
    pub fn from_args() -> Self {
        let mut options = Self::from_arguments(std::env::args(), crate::current_platform());
        options.capture_fxaa = std::env::var("SABRINA_CAPTURE_AA").as_deref() == Ok("fxaa");
        if let Some(directory) = std::env::var_os("SABRINA_CAPTURE_FRAMES") {
            assert!(
                matches!(
                    options.capture.as_deref(),
                    Some(
                        "demo"
                            | "pose-idle"
                            | "pose-stroke"
                            | "pose-face-sing"
                            | "credits"
                            | "hr-credits"
                            | "it-credits"
                    )
                ),
                "SABRINA_CAPTURE_FRAMES requires a demo, pose-idle, pose-stroke, pose-face-sing or credits capture"
            );
            let directory = std::path::PathBuf::from(directory);
            std::fs::create_dir_all(&directory)
                .expect("SABRINA_CAPTURE_FRAMES must point to a writable directory");
            options.capture_frames = Some(directory);
        }
        options
    }

    pub fn window_system_label(&self) -> &'static str {
        self.window_system
            .or_else(|| {
                detected_window_system(
                    has_nonempty_env("WAYLAND_DISPLAY"),
                    has_nonempty_env("WAYLAND_SOCKET"),
                    has_nonempty_env("DISPLAY"),
                )
            })
            .map_or("Unknown", WindowSystem::label)
    }

    #[cfg(target_os = "linux")]
    pub fn apply_window_system_override(&self) {
        assert!(
            !self.window_system_conflict,
            "Use either --x11 or --wayland, not both"
        );
        match self.window_system {
            Some(WindowSystem::X11) => {
                assert!(
                    has_nonempty_env("DISPLAY"),
                    "--x11 requires DISPLAY to be set"
                );
                // SAFETY: called before Bevy starts any threads, so no other thread can
                // read or mutate the process environment while these values are removed.
                unsafe {
                    std::env::remove_var("WAYLAND_DISPLAY");
                    std::env::remove_var("WAYLAND_SOCKET");
                }
            }
            Some(WindowSystem::Wayland) => assert!(
                has_nonempty_env("WAYLAND_DISPLAY") || has_nonempty_env("WAYLAND_SOCKET"),
                "--wayland requires WAYLAND_DISPLAY or WAYLAND_SOCKET to be set"
            ),
            None => {}
        }
    }

    fn from_arguments(
        arguments: impl IntoIterator<Item = impl AsRef<str>>,
        platform: crate::Platform,
    ) -> Self {
        let mut options = Self::default();
        let mut direct_draw = None;
        for argument in arguments {
            let argument = argument.as_ref();
            if argument == "--fullhd" {
                options.fullhd = true;
            }
            if argument == "--verify-input" {
                options.verify = true;
            }
            if argument == "--wgi" {
                options.wgi = true;
            }
            if argument == "--direct-draw" {
                direct_draw = Some(true);
            }
            if argument == "--indirect-draw" {
                direct_draw = Some(false);
            }
            if let Some(backend) = RenderBackend::from_flag(argument) {
                options.backend = Some(backend);
            }
            if let Some(window_system) = WindowSystem::from_flag(argument) {
                if options
                    .window_system
                    .is_some_and(|previous| previous != window_system)
                {
                    options.window_system_conflict = true;
                }
                options.window_system = Some(window_system);
            }
            if let Some(kind) = argument.strip_prefix("--capture-") {
                options.capture = Some(kind.into());
                options.school = kind == "school";
            }
        }
        options.direct_draw = direct_draw.unwrap_or_else(|| {
            crate::selected_backend(platform, options.backend) == RenderBackend::Dx12
        });
        options
    }
}

fn has_nonempty_env(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn detected_window_system(
    wayland_display: bool,
    wayland_socket: bool,
    x11_display: bool,
) -> Option<WindowSystem> {
    if wayland_display || wayland_socket {
        Some(WindowSystem::Wayland)
    } else if x11_display {
        Some(WindowSystem::X11)
    } else {
        None
    }
}

#[derive(Resource)]
pub struct Simulation(pub sim::World);

#[derive(Resource, Default)]
pub struct PendingInput(pub sim::Input);

#[derive(Resource, Default)]
pub struct FrameEvents(pub Vec<sim::Events>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Loading,
    Menu,
    Playing,
    Pause,
    Settings,
    TailColor,
    Help,
    Credits,
    GameOver,
    Victory,
    Language,
}

impl Screen {
    pub fn is_reading(self) -> bool {
        matches!(self, Self::Help | Self::Credits)
    }
}

#[derive(Resource)]
pub struct SessionUi {
    pub screen: Screen,
    pub return_to: Screen,
    pub started: bool,
    pub pointer_mode: bool,
    pub elapsed: f32,
    pub notice: String,
    pub notice_time: f32,
    pub score_time: f32,
    pub caption: String,
    pub loaded: bool,
}

impl Default for SessionUi {
    fn default() -> Self {
        Self {
            screen: Screen::Loading,
            return_to: Screen::Menu,
            started: false,
            pointer_mode: false,
            elapsed: 0.0,
            notice: String::new(),
            notice_time: 0.0,
            score_time: 0.0,
            caption: String::new(),
            loaded: false,
        }
    }
}

impl SessionUi {
    pub fn paused(&self) -> bool {
        !matches!(self.screen, Screen::Menu | Screen::Playing)
    }

    pub fn scene_paused(&self) -> bool {
        self.paused() && !self.screen.is_reading()
    }
}

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SessionUi>()
            .init_resource::<PendingInput>()
            .init_resource::<FrameEvents>()
            .init_resource::<crate::presentation::Previous>()
            .init_resource::<crate::presentation::Presentation>()
            .add_systems(Startup, setup)
            .add_systems(PreUpdate, input.after(bevy::input::InputSystems))
            .add_systems(Update, update_clock)
            .add_systems(FixedUpdate, tick)
            .add_systems(
                Update,
                crate::presentation::prepare
                    .after(crate::assets::finish_load)
                    .after(update_clock),
            );
    }
}

fn setup(mut commands: Commands, preferences: Res<Preferences>) {
    let mut world = sim::World::default();
    sim::reset(&mut world, 27, preferences.simulation(true));
    sim::add_fish(&mut world, 16, false);
    world.sabrina.motion.pos = sim::v(4.0, 6.0);
    commands.insert_resource(Simulation(world));
}

pub fn begin(
    world: &mut sim::World,
    ui: &mut SessionUi,
    preferences: &Preferences,
    aquarium: bool,
) {
    sim::reset(
        world,
        27 + (ui.elapsed * 10.0) as u32,
        preferences.simulation(aquarium),
    );
    world.points.best_score = preferences.best;
    ui.screen = Screen::Playing;
    ui.started = true;
    ui.pointer_mode = false;
    ui.score_time = 0.0;
    ui.caption.clear();
}

pub fn home(world: &mut sim::World, ui: &mut SessionUi, preferences: &Preferences) {
    sim::reset(world, 27, preferences.simulation(true));
    sim::add_fish(world, 16, false);
    world.sabrina.motion.pos = sim::v(4.0, 6.0);
    ui.screen = Screen::Menu;
    ui.started = false;
    ui.pointer_mode = false;
    ui.caption.clear();
}

pub fn pause(ui: &mut SessionUi) {
    match ui.screen {
        Screen::Playing => ui.screen = Screen::Pause,
        Screen::Pause => ui.screen = Screen::Playing,
        Screen::TailColor => ui.screen = Screen::Settings,
        Screen::Settings | Screen::Help | Screen::Credits | Screen::Language => {
            ui.screen = ui.return_to
        }
        _ => {}
    }
}

fn update_clock(time: Res<Time>, mut ui: ResMut<SessionUi>) {
    ui.elapsed += time.delta_secs();
    ui.notice_time = (ui.notice_time - time.delta_secs()).max(0.0);
    if !ui.paused() {
        ui.score_time = (ui.score_time - time.delta_secs()).max(0.0)
    }
}

pub fn input(
    mut stick_held: Local<bool>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    pads: Query<&Gamepad>,
    hints: Res<crate::controls::Hints>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut ui: ResMut<SessionUi>,
    mut pending: ResMut<PendingInput>,
    mut prefs: ResMut<Preferences>,
    options: Res<Options>,
    mut simulation: ResMut<Simulation>,
) {
    if options.capture.is_some() {
        return;
    }
    if !window.focused && !options.verify {
        pending.0 = sim::Input::default();
        simulation.0.sabrina.wave.cancel_charge();
        ui.pointer_mode = false;
        return;
    }
    let mut pausing = keys.just_pressed(KeyCode::Escape);
    let mut toggle = keys.just_pressed(KeyCode::KeyQ);
    let mut wave = keys.just_pressed(KeyCode::KeyF) || mouse.just_pressed(MouseButton::Left);
    let mut wave_held = keys.pressed(KeyCode::KeyF) || mouse.pressed(MouseButton::Left);
    let mut cast = keys.just_pressed(KeyCode::Space) || mouse.just_pressed(MouseButton::Right);
    let mut movement = Vec2::ZERO;
    let mut tap = Vec2::ZERO;
    for (letter, arrow, direction) in [
        (KeyCode::KeyW, KeyCode::ArrowUp, Vec2::Y),
        (KeyCode::KeyS, KeyCode::ArrowDown, Vec2::NEG_Y),
        (KeyCode::KeyA, KeyCode::ArrowLeft, Vec2::NEG_X),
        (KeyCode::KeyD, KeyCode::ArrowRight, Vec2::X),
    ] {
        if keys.pressed(letter) || keys.pressed(arrow) {
            movement += direction;
        }
        if keys.just_pressed(letter) || keys.just_pressed(arrow) {
            tap = direction;
        }
    }
    use sim::moves::Trick;
    let chord = |direction: Vec2| {
        if direction.y.abs() >= direction.x.abs() {
            if direction.y > 0.0 {
                Trick::Arch
            } else {
                Trick::Sweep
            }
        } else if direction.x < 0.0 {
            Trick::RollLeft
        } else {
            Trick::RollRight
        }
    };
    let shifts = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
    let mut trick = if keys.just_pressed(KeyCode::KeyR) {
        Some(Trick::Backflip)
    } else if keys.any_pressed(shifts) && tap != Vec2::ZERO {
        Some(chord(tap))
    } else if keys.any_just_pressed(shifts) && movement != Vec2::ZERO {
        Some(chord(movement))
    } else {
        None
    };
    if let Some(pad) = hints.active.and_then(|entity| pads.get(entity).ok()) {
        let stick = pad.left_stick();
        let stick_length = stick.length();
        // Re-arm only after returning to neutral. Holding or rotating the
        // stick through a turn must never count as two flicks.
        if stick_length < 0.3 {
            *stick_held = false;
        } else if !*stick_held && stick_length > 0.7 {
            *stick_held = true;
            tap = if stick.x.abs() > stick.y.abs() {
                Vec2::X * stick.x.signum()
            } else {
                Vec2::Y * stick.y.signum()
            };
            if pad.pressed(GamepadButton::North) {
                trick = Some(chord(tap));
            }
        }
        if stick_length > 0.55 && pad.just_pressed(GamepadButton::North) {
            trick = Some(chord(stick));
        }
        if pad.just_pressed(GamepadButton::LeftTrigger) {
            trick = Some(Trick::Backflip);
        }
        if stick_length > 0.2 {
            movement += stick * ((stick_length - 0.2) / 0.8 / stick_length);
        }
        pausing |= pad.just_pressed(GamepadButton::Start);
        toggle |= pad.just_pressed(GamepadButton::East);
        wave |= pad.just_pressed(GamepadButton::South);
        wave_held |= pad.pressed(GamepadButton::South);
        cast |=
            pad.just_pressed(GamepadButton::West) || pad.just_pressed(GamepadButton::RightTrigger);
    }
    if pausing {
        let screen = ui.screen;
        pause(&mut ui);
        if ui.screen != screen {
            pending.0 = sim::Input::default();
            simulation.0.sabrina.wave.cancel_charge();
            prefs.save();
            return;
        }
    }
    if keys.just_pressed(KeyCode::F11) {
        prefs.fullscreen = !prefs.fullscreen;
        window.mode = if prefs.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
        prefs.save();
    }
    if ui.screen != Screen::Playing {
        pending.0 = sim::Input::default();
        simulation.0.sabrina.wave.cancel_charge();
        return;
    }
    if motion.delta.length() > 1.0 {
        ui.pointer_mode = true
    }
    if movement.length() > 0.1 {
        ui.pointer_mode = false
    }
    pending.0.movement = sim::v(movement.x, movement.y);
    // Pointer target is projected in tick, after any fixed-step movement.
    if ui.pointer_mode
        && let (Some(pos), Ok((camera, transform))) = (window.cursor_position(), camera.single())
        && let Ok(ray) = camera.viewport_to_world(transform, pos)
    {
        let t = -ray.origin.z / ray.direction.z;
        let p = ray.origin + ray.direction * t;
        pending.0.movement = sim::v(p.x, p.y);
    }
    // Keep press edges pending across render frames without a fixed tick.
    if tap != Vec2::ZERO {
        pending.0.tap = sim::v(tap.x, tap.y);
    }
    pending.0.trick = trick.or(pending.0.trick);
    // UI consumes pointer clicks before tick so a button cannot also cast a crystal.
    pending.0.cast |= cast;
    pending.0.wave |= wave;
    pending.0.wave_held = wave_held;
    pending.0.toggle_song |= toggle;
}

fn tick(
    mut simulation: ResMut<Simulation>,
    mut ui: ResMut<SessionUi>,
    mut pending: ResMut<PendingInput>,
    mut events: ResMut<FrameEvents>,
    mut prefs: ResMut<Preferences>,
    options: Res<Options>,
    mut capture_action: Local<bool>,
    mut demo_tick: Local<u32>,
    mut previous: ResMut<crate::presentation::Previous>,
) {
    // Advance the facial animation while holding the singing close-up.
    if ui.loaded
        && !ui.paused()
        && options.capture_frames.is_some()
        && options.capture.as_deref() == Some("pose-face-sing")
    {
        simulation.0.session.time += 1.0 / 60.0;
        return;
    }
    if !ui.loaded
        || ui.paused()
        || options.capture.as_deref().is_some_and(|k| {
            k.starts_with("graphics-")
                || (k.starts_with("pose-") && k != "pose-idle" && k != "pose-stroke")
                || k == "rig"
        })
    {
        return;
    }
    let mut input = pending.0;
    if options.capture.as_deref() == Some("demo") {
        *demo_tick += 1;
        input.movement = match *demo_tick {
            120..=210 => sim::v(0.65, 0.0),
            260..=360 => sim::v(-0.65, 0.25),
            500..=620 => sim::v(-0.5, -0.25),
            740..=810 => sim::v(0.5, 0.0),
            _ => sim::v(0.0, 0.0),
        };
        input.toggle_song = matches!(*demo_tick, 360 | 480);
        input.cast = matches!(*demo_tick, 60 | 900);
        input.wave = matches!(*demo_tick, 240 | 600 | 840);
    }
    if let Some(kind) = &options.capture
        && kind != "demo"
    {
        let due = match kind.as_str() {
            "throw" => 3.25,
            "wave" => 3.5,
            "wave-charge" => 2.0,
            "combat" => 1.5,
            _ => 1.0,
        };
        if !*capture_action && simulation.0.session.time >= due {
            *capture_action = true;
            input.cast = kind == "throw" || kind == "crystal" || kind == "combat";
            input.toggle_song = kind == "song";
            input.wave = kind == "wave" || kind == "wave-charge";
        }
        input.wave_held = kind == "wave-charge";
    }
    if ui.pointer_mode {
        input.movement = (input.movement - simulation.0.sabrina.motion.pos) * 0.5;
    }
    if options.capture.as_deref() == Some("pose-idle") {
        input.movement = sim::v(0.0, 0.0);
    }
    if options.capture.as_deref() == Some("pose-stroke") {
        input.movement = sim::v(0.65, 0.0);
    }
    // Consume one-shot actions once, even when a rendered frame runs several ticks.
    pending.0.tap = sim::V2::default();
    pending.0.trick = None;
    pending.0.cast = false;
    pending.0.wave = false;
    pending.0.toggle_song = false;
    simulation.0.settings.reduced_motion = prefs.reduced_motion;
    previous.0 = Some(simulation.0.clone());
    let frame_events = sim::step(&mut simulation.0, 1.0 / 60.0, input);
    if options.capture.as_deref() == Some("pose-stroke") {
        simulation.0.sabrina.motion.pos = sim::v(0.0, 8.0);
    }
    if frame_events.visit_ended {
        ui.score_time = 10.0;
        prefs.best = prefs.best.max(simulation.0.points.best_score);
        if options.capture.is_none() && !options.verify {
            prefs.save()
        }
    }
    if frame_events.game_over {
        ui.screen = Screen::GameOver
    } else if frame_events.victory {
        ui.screen = Screen::Victory;
        ui.score_time = 0.0;
        ui.notice_time = 0.0;
        ui.caption.clear();
    }
    events.0.push(frame_events);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::{
        InputPlugin,
        gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent},
    };
    use std::time::Duration;

    #[test]
    fn draw_defaults_follow_the_selected_backend() {
        use crate::Platform::{Apple, Other, Windows};

        for platform in [Windows, Apple, Other] {
            for flag in [
                None,
                Some("--dx12"),
                Some("--vulkan"),
                Some("--metal"),
                Some("--opengl"),
            ] {
                let options = Options::from_arguments(flag, platform);
                let backend = crate::selected_backend(platform, options.backend);
                assert_eq!(
                    options.direct_draw,
                    backend == RenderBackend::Dx12,
                    "{platform:?}, {flag:?}"
                );
            }
        }
        assert!(Options::from_arguments(["sabrina"], Windows).direct_draw);
        assert!(!Options::from_arguments(["sabrina"], Apple).direct_draw);
        assert!(!Options::from_arguments(["sabrina"], Other).direct_draw);
    }

    #[test]
    fn draw_flags_override_defaults_regardless_of_backend_flag_order() {
        use crate::Platform::{Apple, Other, Windows};

        for platform in [Windows, Apple, Other] {
            for backend in ["--dx12", "--vulkan", "--metal", "--opengl"] {
                for (draw, expected) in [("--direct-draw", true), ("--indirect-draw", false)] {
                    for arguments in [[backend, draw], [draw, backend]] {
                        let options = Options::from_arguments(arguments, platform);
                        assert_eq!(options.direct_draw, expected, "{platform:?}, {arguments:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn last_draw_flag_wins() {
        for platform in [
            crate::Platform::Windows,
            crate::Platform::Apple,
            crate::Platform::Other,
        ] {
            assert!(
                Options::from_arguments(["--indirect-draw", "--direct-draw"], platform).direct_draw
            );
            assert!(
                !Options::from_arguments(["--direct-draw", "--indirect-draw"], platform)
                    .direct_draw
            );
        }
    }

    #[test]
    fn draw_selection_preserves_other_runtime_options() {
        let options = Options::from_arguments(
            [
                "--fullhd",
                "--verify-input",
                "--capture-school",
                "--indirect-draw",
                "--dx12",
            ],
            crate::Platform::Windows,
        );
        assert!(options.fullhd);
        assert!(options.verify);
        assert!(options.school);
        assert_eq!(options.capture.as_deref(), Some("school"));
        assert_eq!(options.backend, Some(RenderBackend::Dx12));
        assert!(!options.direct_draw);
    }

    #[test]
    fn wgi_is_opt_in_and_does_not_change_renderer_selection() {
        assert!(!Options::from_arguments(["sabrina"], crate::Platform::Windows).wgi);
        let options = Options::from_arguments(["--wgi", "--vulkan"], crate::Platform::Windows);
        assert!(options.wgi);
        assert_eq!(options.backend, Some(RenderBackend::Vulkan));
        assert!(!options.direct_draw);
    }

    #[test]
    fn window_system_flags_parse_both_requested_casings() {
        for (flag, window_system) in [
            ("--x11", WindowSystem::X11),
            ("--X11", WindowSystem::X11),
            ("--wayland", WindowSystem::Wayland),
            ("--Wayland", WindowSystem::Wayland),
        ] {
            let options = Options::from_arguments([flag], crate::Platform::Other);
            assert_eq!(options.window_system, Some(window_system));
            assert!(!options.window_system_conflict);
        }
    }

    #[test]
    fn conflicting_window_system_flags_are_reported() {
        let options = Options::from_arguments(["--x11", "--wayland"], crate::Platform::Other);
        assert!(options.window_system_conflict);
        assert_eq!(options.window_system, Some(WindowSystem::Wayland));
    }

    #[test]
    fn automatic_window_system_detection_prefers_wayland() {
        assert_eq!(
            detected_window_system(true, false, true),
            Some(WindowSystem::Wayland)
        );
        assert_eq!(
            detected_window_system(false, true, true),
            Some(WindowSystem::Wayland)
        );
        assert_eq!(
            detected_window_system(false, false, true),
            Some(WindowSystem::X11)
        );
        assert_eq!(detected_window_system(false, false, false), None);
    }

    #[test]
    fn quick_gameplay_taps_survive_frames_with_zero_or_multiple_fixed_ticks() {
        for fps in [20.0, 60.0, 144.0, 240.0] {
            let mut app = App::new();
            let preferences = Preferences::default();
            let mut world = sim::World::default();
            sim::reset(&mut world, 27, preferences.simulation(true));
            app.add_plugins((MinimalPlugins, InputPlugin))
                .init_resource::<crate::controls::Hints>()
                .init_resource::<PendingInput>()
                .init_resource::<FrameEvents>()
                .init_resource::<crate::presentation::Previous>()
                .insert_resource(preferences)
                .insert_resource(Simulation(world))
                .insert_resource(Options {
                    verify: true,
                    ..default()
                })
                .insert_resource(SessionUi {
                    screen: Screen::Playing,
                    loaded: true,
                    ..default()
                })
                .insert_resource(Time::<Fixed>::from_hz(60.0))
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    Duration::from_secs_f64(1.0 / fps),
                ))
                .add_systems(
                    PreUpdate,
                    (crate::controls::update, input)
                        .chain()
                        .after(bevy::input::InputSystems),
                )
                .add_systems(FixedUpdate, tick);
            app.world_mut().spawn((
                Window {
                    focused: true,
                    ..default()
                },
                PrimaryWindow,
            ));
            let pad = app.world_mut().spawn(Gamepad::default()).id();
            app.update();
            for expected in [true, false, true, false, true, false] {
                for value in [1.0, 0.0] {
                    app.world_mut().write_message(RawGamepadEvent::Button(
                        RawGamepadButtonChangedEvent::new(pad, GamepadButton::East, value),
                    ));
                }
                for _ in 0..12 {
                    app.update();
                }
                assert_eq!(
                    app.world().resource::<Simulation>().0.sabrina.song.active,
                    expected,
                    "A quick song tap must be consumed exactly once at {fps} FPS"
                );
                assert!(!app.world().resource::<PendingInput>().0.toggle_song);
            }
            for value in [1.0, 0.0] {
                app.world_mut().write_message(RawGamepadEvent::Button(
                    RawGamepadButtonChangedEvent::new(pad, GamepadButton::South, value),
                ));
            }
            for _ in 0..12 {
                app.update();
            }
            let wave = app.world().resource::<Simulation>().0.sabrina.wave;
            assert_eq!(wave.cast_id, 1, "Quick wave tap at {fps} FPS");
            assert_eq!(wave.scale, 1.0);
            {
                let mut simulation = app.world_mut().resource_mut::<Simulation>();
                simulation.0.sabrina.wave.cooldown = 0.0;
                simulation.0.sabrina.wave.active = false;
            }
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(pad, GamepadButton::South, 1.0),
            ));
            for _ in 0..(3.2_f64 * fps).ceil() as usize {
                app.update();
            }
            let wave = app.world().resource::<Simulation>().0.sabrina.wave;
            assert_eq!(wave.cast_id, 2, "Held wave at {fps} FPS");
            assert_eq!(wave.scale, 2.0);
            assert!(!wave.charging);
        }
    }
}
