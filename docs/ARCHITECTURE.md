# How the game works

If a fish swims the wrong way, start in [`reef_sim`](../src/reef_sim/src/). If it swims the right way but looks upside down, start in [`sabrina`](../src/sabrina/src/).

`reef_sim` runs the game rules without Bevy. `sabrina` collects input, runs the simulation at 60 ticks per second and turns its snapshots and events into pictures, sound and controller feedback. You can test the rules without opening a window.

## From input to a frame

1. [`app.rs`](../src/sabrina/src/app.rs) buffers button presses until a fixed tick consumes them. A quick tap must survive a frame with no tick, but must not repeat if several ticks run in one frame.
2. [`reef_sim::step`](../src/reef_sim/src/lib.rs) advances timers and maneuvers, then updates the song, Sabrina’s movement and the population. It resolves the crystal and wave before fish move, then handles contacts, stings, feeding, recovery and scoring.
3. [`presentation.rs`](../src/reef_sim/src/presentation.rs) interpolates between simulation snapshots. The [Bevy presentation layer](../src/sabrina/src/presentation.rs) uses the result to draw the scene. Rendered positions never feed back into the rules.

[`World`](../src/reef_sim/src/world.rs) has room for 72 fish and four jellyfish. A slot gets a new generation ID when it’s reused, so a crystal aimed at a departed jellyfish can’t lock onto its replacement. The simulation uses a seeded MT19937 generator. Keep the tick order, slot order and number of random draws stable when refactoring. Changing any of them can change a replay.

### Why fish sometimes overlap

In the original Scratch game, each fish turned a little on every tick. [`fish.rs`](../src/reef_sim/src/fish.rs) carries that turn forward rather than swinging around a fixed heading. Each fish has its own rhythm, so some dive while others climb. They start turning before the edge of the reef to leave room for the bend.

Free swimmers can cross each other’s paths. When two fish follow the same song, [`contacts.rs`](../src/reef_sim/src/contacts.rs) gradually separates them over the first 0.4 seconds they spend together. That keeps a pair caught in mid-crossing from snapping apart. Spacing stops if either fish stops following, teleports or gets swept up in a wave.

Each [jellyfish](../src/reef_sim/src/jellyfish.rs) has a separate random seed for its current. After 4.5 seconds it switches from arriving to drifting. It doesn’t steer toward fish, but it can eat them on contact. The song attracts arriving and hungry jellyfish. A bubble stops swimming, stinging and feeding, but a wave can still push the jellyfish.

### When a round ends

[`encounters.rs`](../src/reef_sim/src/encounters.rs) keeps the round open until the last jellyfish disappears. A departing jellyfish can still sting or eat, even though it can no longer take damage or become a crystal target. Losing the last fish or the last of Sabrina’s health takes priority over winning.

The HUD uses `current_total_score()` to add the active round to the total from completed rounds. At the end of a round, `finish_visit()` awards the survivor bonus, adds the subtotal once and updates the best single round. After round ten it also marks the game won.

[`balance.rs`](../src/reef_sim/src/balance.rs) limits rescue points to one award per fish per round across all three spells. Two distance checks serve different purposes:

- `threat_distance()` ignores a jellyfish in a bubble when deciding whether a fish is in danger.
- `clear_of_visitors()` requires six units of clearance from **every** visible jellyfish, including those in bubbles, before a song or wave rescue counts. The bubble could pop while the fish is still nearby.

For movement changes, see [`player.rs`](../src/reef_sim/src/player.rs), [`moves.rs`](../src/reef_sim/src/moves.rs) and [`passage.rs`](../src/reef_sim/src/passage.rs). Spell targeting, timing and knockback live in [`magic.rs`](../src/reef_sim/src/magic.rs).

## Rendering and animation

The game reads embedded assets directly from memory. [`loading.rs`](../src/sabrina/src/loading.rs) shows the background, localized title and font first. After two ready splash frames, `LoadResources` starts loading models and audio and setting up the scene. The loading screen stays visible until the renderer has settled for eight frames. It never waits for the update check.

[`assets.rs`](../src/sabrina/src/assets.rs) shares meshes, textures and clips between actors, but each animated instance has its own skeleton. Hidden fish and jellyfish stop animating. The thresholds for switching to a larger and a smaller mesh differ, so a fish near the cutoff won’t flicker between them.

- **Fish:** [`visuals.rs`](../src/sabrina/src/visuals.rs) points each fish along its interpolated heading. When the fish turns past vertical, it rolls to show its other flank. A small dead zone prevents repeated flips during a steep climb.
- **Sabrina:** The game blends Blender clips with pose corrections, facial expressions and a spring-driven [braid](../src/sabrina/src/hair.rs). Gameplay uses contact samples exported from the same poses. If you change a clip, follow the [art workflow](CHARACTER_PIPELINE.md) rather than editing `generated_contacts.rs`.
- **Pause, Help and Credits:** Pause freezes the displayed pose. Help and Credits run a separate aquarium. Opening the first page saves the pose, animation, hair springs, fish transforms and crystal trail. Switching pages keeps that snapshot so returning to Pause restores the same frame.

## Input, sound and settings

[`controls.rs`](../src/sabrina/src/controls.rs) selects one active controller for both input and button hints. Menu navigation has its own repeat delay and stick thresholds. Windows uses [XInput](../src/sabrina/src/xinput.rs) by default. `--wgi` switches to Bevy/GilRs, also used on Linux and macOS. [Rumble](../src/sabrina/src/rumble.rs) responds to gameplay events and stops on focus loss, menu entry or a controller change.

[`ui.rs`](../src/sabrina/src/ui.rs) builds menus and the HUD using [`translations.json`](../src/sabrina/src/translations.json). [`audio.rs`](../src/sabrina/src/audio.rs) crossfades between the calm and encounter music, plays a cue when jellyfish arrive and lowers the music while Sabrina speaks or sings.

[`settings.rs`](../src/sabrina/src/settings.rs) saves preferences locally and can import the Godot prototype’s settings without changing the old file. [`updates.rs`](../src/sabrina/src/updates.rs) checks releases on a worker thread. It locks the cache and saves the next deadline before making the request, so simultaneous launches and offline retries don’t cause extra requests. The `steam` feature, mobile targets, captures and `--verify-input` skip this check. See [update notices](../README.md#update-notices) for the schedule.

## Testing a change

Run commands from the repository root. See [building from source](../README.md#building-from-source) for prerequisites. For a rule change, start with `cargo test --locked -p reef_sim`. The [desktop CI workflow](../.github/workflows/rust.yml) runs these checks across Linux, Windows and macOS:

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo check --locked -p sabrina
cargo clippy --locked --workspace --all-targets -- -D warnings
python3 tools/validate_models.py
python3 tools/validate_render_lods.py
python3 tools/export_rust_contacts.py --check
python3 -m unittest discover -s tests -p 'test_export_rust_contacts.py'
python3 -m unittest discover -s tests -p 'test_package_release.py'
```

### Input and performance

These checks open a game window. Use a fresh release build so you’re measuring the code you changed.

```sh
./tools/build.sh
./tools/run.sh --verify-input
./tools/run.sh --capture-school --fullhd
./tools/run.sh --capture-demo --fullhd
```

`--verify-input` exercises input and pause behavior. `--capture-school` runs a 72-fish stress scene. `--capture-demo` plays a scripted encounter. Captures print frame times and save `sabrina-bevy-<scene>.png` in the system temporary directory.

When comparing builds, use the same GPU, resolution, quality and V-sync settings. Compare the median and 95th and 99th percentile frame times. A high average FPS can hide a noticeable stutter.

| To test | Options |
|---|---|
| Renderer | `--dx12` (Windows default), `--vulkan` (Linux default), `--metal` (macOS default), `--opengl` (experimental) |
| Linux window system | `--wayland` or `--x11` instead of automatic selection |
| Draw calls | `--direct-draw` or `--indirect-draw` |
| Window size | `--fullhd` for 1920 × 1080 instead of 1280 × 720 |

An unsupported renderer flag falls back to the platform default. If a supported backend fails to initialize, the game reports the failure instead of trying another one. On Linux, use Vulkan first. OpenGL has failed during window creation in testing. Light graphics reduces rendering work but doesn’t change the driver requirements.

## Packaging a release

On Linux or macOS, `./tools/package-bevy.sh` builds a local release directory under `dist/`. The build script refreshes dependency notices if `cargo-about` is installed. Otherwise it uses the existing notices.

The [release workflow](../.github/workflows/release.yml) runs on tags such as `v1.2.3` or `v1.2.3-beta.1`. It validates the source and assets, regenerates notices and packages all three [desktop targets](../README.md#getting-started). GitHub publishes only after all builds pass and the SHA-256 checksums match. Tags with a prerelease suffix are marked as prereleases.

Windows x86-64 MSVC builds link the C/C++ runtime and DXC statically. If you override `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS`, retain `-C target-feature=+crt-static` from [Cargo’s configuration](../.cargo/config.toml). Release CI checks the executable for external runtime or DXC DLLs. Linux builds still use system glibc, ALSA, libudev and X11/Wayland libraries. macOS uses Apple’s system frameworks.

Packages contain the executable or app bundle and the [required notices](../ASSET_LICENSE.md#distribution-and-commercial-builds). They don’t need a separate `assets/` directory.
