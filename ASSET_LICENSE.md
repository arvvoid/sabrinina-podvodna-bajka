# Asset licensing

The [Apache License 2.0](LICENSE) covers the original source code (including shaders), build and authoring scripts, tests, configuration and technical documentation. It does **not** cover the game content or branding described here.

Sabrina’s characters, story and world, models, packed textures, UI artwork, music and recordings are **all rights reserved** to the extent held by their respective rights holders. The game title and logo are reserved branding. The code license grants no trademark rights beyond its stated exceptions.

Publishing the code does not grant permission to copy, redistribute or commercially reuse the reserved assets. Third-party licenses and permissions previously granted by the applicable rights holders remain unchanged.

## Where the assets came from

The [original Scratch game](https://scratch.mit.edu/projects/1203591608/) is the design reference. Its assets retain their existing licenses and permissions. The 3D artwork was created using generative AI and Blender. Rain v3.4 served as a visual reference for the transitions around the eye sockets, cheeks and jaw.

| Asset | Source |
|---|---|
| Sabrina and twelve fish | Adapted from models supplied by the owner. Blender sources are in `art/characters/`. |
| Jellyfish | Original project artwork in `art/characters/jellyfish.blend`. |
| Reef | Adapted from an underwater ruins model supplied by the owner. See `art/environments/reef_ruins.blend`. |
| Crystal | Adapted from a crystal model supplied by the owner. See `art/props/ocean_crystal.blend`. |
| Lower-detail meshes | The same rights and restrictions apply as for the original models. |
| Voices and magic sounds | Recordings from the Scratch game. |
| Music and arrival cue | Generated MIDI compositions supplied by the owner in `art/music/`, rendered to `assets/audio/` with FluidSynth and FluidR3 GM. Both the MIDI files and the recordings are reserved. |
| Interface and icons | Project artwork in `assets/ui/` and `art/icons/`, including SVG, PNG and JPEG files. The loading screen, English, Croatian and Italian title images and application icon were supplied for this project. The same restrictions apply to derived ICO, ICNS and window icons. |

## Third-party assets

- **FluidR3 GM:** The instrument samples are MIT licensed. See `assets/audio/LICENSE-FluidR3.txt`. Neither the soundfont nor FluidSynth is bundled with the game or needed to play it.
- **DejaVu Sans:** See `assets/fonts/LICENSE-DejaVu.txt` for its license.
- **Alegreya:** The game uses the unmodified font by Juan Pablo del Peral and Huerta Tipográfica from [Google Fonts](https://github.com/google/fonts/tree/main/ofl/alegreya). The SIL Open Font License 1.1 permits commercial use, embedding and redistribution with the game. The font may not be sold on its own. See `assets/fonts/LICENSE-Alegreya.txt`.

## Distribution and commercial builds

Distribution of reserved content requires permission from the relevant rights holders. This also applies when the assets are embedded in an executable. Official commercial builds combine separately licensed content with code that remains under Apache 2.0. This notice does not introduce a separate commercial-build EULA.

Steamworks, Android and iOS SDK components are subject to their own platform terms. Do not redistribute SDK files or other restricted material without authorization.

For an authorized release, keep the applicable third-party notices. Desktop packages include these files in addition to the runtime assets and notices embedded in the executable:

- `LICENSE` and `NOTICE` at the package root
- `licenses/ASSET_LICENSE.txt`, an unchanged copy of this file
- `licenses/LICENSE-Alegreya.txt`, `licenses/LICENSE-DejaVu.txt` and `licenses/LICENSE-FluidR3.txt`
- `licenses/THIRD_PARTY_LICENSES.txt` for Rust dependencies

Including these notices does not itself grant permission to redistribute reserved content.
