# Sabrinina podvodna bajka

**Sabrina's Underwater Fairy Tale** is a game I’m making with my daughter Sabrina. You play as a mermaid who protects a school of tropical fish from hungry jellyfish. Or you can turn the jellyfish off and just swim.

[![Build and test](https://github.com/arvvoid/sabrinina-podvodna-bajka/actions/workflows/rust.yml/badge.svg)](https://github.com/arvvoid/sabrinina-podvodna-bajka/actions/workflows/rust.yml)
[![CodeQL](https://github.com/arvvoid/sabrinina-podvodna-bajka/actions/workflows/github-code-scanning/codeql/badge.svg)](https://github.com/arvvoid/sabrinina-podvodna-bajka/actions/workflows/github-code-scanning/codeql)
[![Code: Apache 2.0](https://img.shields.io/badge/Code-Apache%202.0-green.svg)](LICENSE)

[Download the game](https://github.com/arvvoid/sabrinina-podvodna-bajka/releases) · [Watch 20 seconds of gameplay with music](docs/media/gameplay.mp4) · [Build from source](#building-from-source)

![Sabrina swimming among tropical fish in the reef](docs/screenshots/gameplay.png)

## How it started

Sabrina was four when we made [the first version in Scratch](https://scratch.mit.edu/projects/1203591608/). She came up with the mermaid, the fish, the hungry jellyfish and the magic. My job as Dad was to help her work out how to make it all happen on screen.

I tried a [3D version in Godot and C++](https://github.com/arvvoid/sabrinina-podvodna-bajka/tree/legacy_godot) before rebuilding the game in Rust and Bevy. I wanted to keep the side view, the original voices and those quiet stretches between visits when you can watch the fish go by.

**Original idea:** Sabrina Dežulović · **Development:** Luka Dežulović

## Getting started

Extract the archive for your computer. The game includes its own models, music and other assets.

| Platform | How to start |
|---|---|
| Windows x86-64 | Open `sabrina.exe`. You don’t need a separate Visual C++ Redistributable or shader compiler. |
| Linux x86-64 | Run `./sabrina` in the extracted folder. The release targets Ubuntu 24.04 or compatible newer systems with Vulkan drivers. |
| macOS on Apple Silicon | Open `Sabrina.app`. The app is unsigned and not notarized. I haven’t tested it on a Mac yet. |

I’ve tested the game on Linux and Windows. It’s playable and still in development. I’d like to release it on Steam first, then explore Android and iOS. There’s no release date for those versions.

Choose **Language** on the main menu for English, Croatian or Italian. For a first swim, try **Quiet aquarium**. There are no jellyfish, rounds or scores, and you can stay as long as you like.

## How to play

Keep Sabrina and at least one fish alive through ten rounds. New fish arrive between rounds. Each jellyfish has 100 health and grows as it eats. Even after you defeat it, **stay clear until it swims away**. It can still sting Sabrina or eat an unprotected fish on its way out.

Sabrina starts to heal after eight seconds without a sting. In Settings you can choose **Gentle** or **Lively** play and limit how many jellyfish visit in rounds 1–9. Four always arrive in the last round.

[![Gameplay preview showing the crystal, wave and song](docs/media/gameplay-preview.gif)](docs/media/gameplay.mp4)

### Magic

**Wave** pushes fish and jellyfish away from you. Tap for a quick wave, or hold for three seconds to send one twice as wide and twice as far. Both deal 10 damage per jellyfish. A normal wave takes three seconds to recharge. A large one takes nine.

**Song** draws nearby fish *and* jellyfish toward you. Try singing just close enough to lure a jellyfish away from the school. The song’s reach shrinks as you use energy. Stop early and you can sing again right away. Run out and you’ll have to wait for a full recharge.

**Crystal** brings fish it touches back to Sabrina with a brief shield. In Gentle play, the crystal aims for you. In Lively play, aim the first throw by swimming in the direction you want it to go.

- Press Crystal again within 1.5 seconds of a hit to target the nearest jellyfish you haven’t hit yet. You can hit up to four, dealing 40, 20, 10 and 5 damage in turn.
- A jellyfish that survives a hit spends three seconds in a bubble. It can’t sting or eat, but you can still push it with a wave.
- The cooldown starts at 12 seconds on launch and increases by two seconds per extra hit.

### Scoring

The score on screen adds up across rounds. **Best visit** on the main menu is your highest score for a single completed round, saved locally across difficulty settings.

| What happened | Points |
|---|---:|
| Damage dealt | +1 per health point removed |
| Jellyfish defeated | +100 |
| Fish rescued from danger | +50, once per fish per round |
| Fish still alive when the last jellyfish leaves | +25 each |
| Sabrina gets stung | Up to −100 from the current round |

## Controls

| Action | Keyboard or mouse | Xbox | PlayStation |
|---|---|---|---|
| Swim | Mouse, WASD or arrow keys | Left stick | Left stick |
| Wave | Left click or F | A | × |
| Start or stop singing | Q | B | ○ |
| Throw or redirect the crystal | Right click or Space | X or RB | □ or R1 |
| Pause | Esc | Start | Options |
| Toggle fullscreen | F11 | Settings | Settings |
| Corkscrew | Shift + left or right | Y + stick left or right | △ + stick left or right |
| Backflip | R | LB | L1 |
| Tail sweep | Shift + down | Y + stick down | △ + stick down |
| Reef passage | Shift + up | Y + stick up | △ + stick up |

You can also click the magic icons at the bottom of the screen. They show how much energy or recharge time you have left.

- **Dash:** Tap the same direction twice within 0.3 seconds using WASD or the arrow keys. On a controller, flick the left stick twice, letting it return to center in between. Double-tap up for a rising pirouette.
- **Tail sweep:** Nudge fish behind Sabrina without spending magic or disturbing jellyfish.
- **Reef passage:** Finish casting, stop singing and swim to the rock arch on the left. When the prompt appears, use the passage move to swim behind the reef and come out between the columns on the right.

With **Reduced motion** on, the pirouette, corkscrew and backflip become directional dashes.

### Controllers

Use the D-pad or left stick to navigate menus. Button hints follow the active controller. Vibration is optional and depends on your controller and driver.

Windows uses XInput by default. In Steam Input, choose a **Gamepad** layout. If Steam presents your PlayStation controller as an Xbox controller, you’ll see Xbox buttons. For a directly connected Sony or generic controller, try `sabrina.exe --wgi`.

## Settings

Sabrina’s tail can keep its original colors (**None**) or use Natural green, Violet, Pink, Lagoon blue, Coral, Gold or **Magic**. Magic sends waves of color along the tail and fins. Reduced motion keeps those colors still.

The game starts in fullscreen with V-sync on and **Balanced** graphics. If it runs slowly, try **Light** and turn on the FPS counter to compare.

| Graphics | Antialiasing | Shadows |
|---|---|---|
| Light | Off | Off |
| Balanced | FXAA | 1024 × 1024 |
| High | 4× MSAA | 2048 × 2048, including fish |

Preferences and your best score live in `sabrinina-podvodna-bajka/settings.json` under `%APPDATA%` on Windows, `~/Library/Application Support` on macOS, or `$XDG_CONFIG_HOME` (usually `~/.config`) on Linux.

### Update notices

The standalone desktop game occasionally checks GitHub Releases at startup. It schedules the first check for 1–3 days after first launch and the next for 30–33 days after each attempt. It only checks when you open the game. If a newer stable version is available, you’ll see a notice on the loading screen. The game never downloads or installs updates for you.

The schedule and last known version are stored in `update-check.json` beside your settings. You can play offline.

## Building from source

Install Rust with [rustup](https://rustup.rs/). The repository pins the [Rust toolchain](rust-toolchain.toml) and [dependencies](Cargo.lock). You don’t need Blender or music tools to build or play.

- **Windows:** Install Visual Studio C++ Build Tools, including the Windows SDK and ATL.
- **macOS:** Install the Xcode Command Line Tools.
- **Debian or Ubuntu:** Install the native libraries first:

```sh
sudo apt install build-essential pkg-config libasound2-dev libudev-dev libx11-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libwayland-dev libxkbcommon-dev
```

From the repository root, build and run the game:

```sh
cargo run --locked --release -p sabrina
```

On Linux and macOS, `./tools/build.sh` builds the release executable and `./tools/run.sh` runs it. The run script only builds if the executable is missing, so run the build script again after changing code. The build script defaults to four jobs. Set `SABRINA_BUILD_JOBS` to change that.

### Working on the game

- [Architecture and tests](docs/ARCHITECTURE.md) explains how the simulation and Bevy fit together, how to check a change and how to package a build.
- [Art workflow](docs/CHARACTER_PIPELINE.md) covers editing the Blender files, exporting models and checking animations in the game.
- [Contributing](CONTRIBUTING.md) explains how I maintain this project.

## License

The [Apache License 2.0](LICENSE) covers the original code, shaders, scripts, tests, configuration and technical documentation. The characters, story, artwork, audio and branding are reserved separately. See the [asset license](ASSET_LICENSE.md) and [NOTICE](NOTICE) before reusing or distributing anything that includes game content.

I want people to be able to learn from the code. Most of all, I hope Sabrina can still find, build and play our game many years from now, long after the original platforms and stores are gone.
