# Editing the game artwork

Start with the saved Blender files in [`art/`](../art/). They contain the meshes, rigs, actions and packed textures. The game reads the exported files in [`assets/`](../assets/), not the Blender files.

Run the commands below from the repository root. If you only want to play, follow the [build instructions](../README.md#building-from-source) instead.

## Exporting Sabrina

1. Open [`art/characters/sabrina.blend`](../art/characters/sabrina.blend). Edit `Sabrina_Surface` for the body, face and costume, `Sabrina_Groom` for the hair, or `Sabrina_Rig` for poses. Save the file.
2. Check the rig, export the saved artwork and validate the results.

   ```sh
   blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/validate_sabrina_rig.py
   blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/export_character.py
   python3 tools/validate_models.py
   python3 tools/export_rust_contacts.py --check
   ```

3. [Check the result in the game](#checking-the-result-in-the-game) before committing the source and any changed outputs together.

The exporter writes `assets/models/sabrina.glb`, samples the poses into `art/characters/sabrina.contacts.json` and regenerates `src/reef_sim/src/generated_contacts.rs`. It needs `rustfmt` for the last step. Don’t edit either contact file by hand. Re-export after changing an action or the geometry used for collisions.

## Editing Sabrina

### Face and expressions

For small changes, select `Sabrina_Surface` and open **Object Data Properties → Shape Keys**. The 14 sliders named `Sculpt / …` adjust the jaw, cheeks, eyes, lips and other features. Save the slider values in the Blender file. The exporter applies the unmuted offsets to a temporary copy of the rest pose and all four expressions. The sliders themselves stay in Blender.

The game blends these four keys **in this order**. Only `Sabrina_Face` and `Sabrina_Features` should move.

| Shape key | What to check at full weight |
|---|---|
| `Blink` | The lids cover the eyes completely, even during a smile or a song. The lashes follow the upper lids. |
| `SoftSmile` | The cheeks and lower lids rise. The mouth corners lift without opening the lips. |
| `Singing` | The jaw pivots below the ears. The lips part, the corners draw inward and the upper teeth stay put. |
| `Wonder` | The brows and upper lids lift slightly. |

Keep the eyes still in every expression and the catchlights on the same side of both pupils. The game adds the head turns and nods. Leave those out of the shape keys. If you replace `assets/audio/siren_song.ogg`, update `song_pose` and the loop duration in [`assets.rs`](../src/sabrina/src/assets.rs) so the vowels still match the recording.

Hide `Sabrina_Groom` to inspect the jaw and neck in profile. The 52 attachment points under the chin and around the nape have matching weights and normals on both sides of the seam. Expression offsets should fade to zero there. Check the seam during `Sing` and the turn in `Greeting`.

### Skin and costume

Use [the loading screen](../assets/ui/loading.jpg) for the costume and proportions and [the app icon](../art/icons/app_icon.png) for the face. The face paint occupies the top-left square of the packed `Sabrina_Complexion` image. Compare the face and neck in a game capture before repainting: the game adds warm fill light that Blender’s viewport won’t show.

Keep `Color` active when exporting. The [skin shader](../assets/shaders/tail.wesl) reads its channels even on opaque materials.

| Surface | Values to preserve |
|---|---|
| `Sabrina_Face` | Alpha is 1 on exposed skin and fades to 0 under the hair. Blue is 1 on dry skin, grading to 0.88 on lips and 0.90 on eyelids for highlights. |
| `Sabrina_Features` | Alpha is 0.44 for eyes, 0.10 for the mouth interior and teeth, and 0 for lashes. |
| Face, torso and arms | Keep roughness near 0.8. The original metallic and roughness maps leave bright patches on the neck and shoulders. |

Select `Sabrina_Trim` on `Sabrina_Surface` to edit the straps, pearls, chain and crescent. In Edit Mode, use **Select Linked** over a bead and keep its weights uniform so it stays round. Match the strap weights to the shoulder beneath them, then check the fit during `Dive` and `Greeting`.

### Hair and braid

Keep the hairline against the forehead, the curls clear of the ears and the scalp pinned to `Head`. Preserve the connected chain from `Hair_0_1` to `Hair_0_10`. Don’t bake motion or facial expressions into the hair. The game animates it with springs in [`hair.rs`](../src/sabrina/src/hair.rs). If you change the braid’s width, check `braid_radius` so the braid still clears the shoulders and tail.

Keep the two hair materials separate and export tangents with the U axis running along the strands. `Sabrina_Hair` uses a 2048 px color atlas and a 1024 px normal map. `Sabrina_Wisps` uses a two-sided 512 px RGBA map with a 0.42 cutout in the GLB. The game blends only the wisps at 62% opacity to soften the fine strands.

### Poses and timing

Edit actions on `Sabrina_Rig` in Blender’s Action Editor. Keep the names, frame ranges and 30 fps timing. Animate in place: the simulation moves Sabrina through the reef.

- Keep the rest axes aligned from `Root` through `Head`. Preserve `Hand_R`, the six connected tail joints, fingers and fins.
- The shoulder and elbow support bones shape the skin without moving the hands. The shoulders counter 48% of upper-arm twist. The rig check allows up to 5% change in elbow thickness and also checks hand travel, reach and loop continuity.
- Release the crystal at frame 33 of the 48-frame `Throw` action. The game and exported contacts use the same 30-degree viewing angle.
- `Greeting` plays from 10 to 16 seconds on each credits pass. Its four strokes need to blend into the swim at both ends. Keep it out of the nine gameplay contact tracks. The route and spin live in [`presentation.rs`](../src/sabrina/src/presentation.rs), and the smile is blended in [`assets.rs`](../src/sabrina/src/assets.rs).

### Optional scripted animations

Use [`rig_sabrina.py`](../tools/blender/rig_sabrina.py) only if you want to change the scripted choreography. **It replaces the selected actions and saves the file.** Normal exports don’t run it. To try new swim strokes without losing hand edits, work on a copy:

```sh
mkdir -p target/animation-preview
cp art/characters/sabrina.blend target/animation-preview/swim.blend
blender --background target/animation-preview/swim.blend --python-exit-code 1 \
  --python tools/blender/rig_sabrina.py -- --swimming-poses
```

| Option | Actions replaced |
|---|---|
| `--swimming-poses` | `Idle`, `Swim`, `Turn_Left`, `Turn_Right`, `Dive` |
| `--greeting` | `Greeting` only. Edit `greeting_arm` in seconds from the start of the clip. |
| `--actions-only` | All ten actions, including `Sing`, `Wave`, `Hurt` and `Throw` |

## Checking the result in the game

A release build normally reads its embedded assets. To see fresh exports without rebuilding, point `SABRINA_ASSETS` at the local asset directory. For example:

```sh
SABRINA_ASSETS="$PWD/assets" ./tools/run.sh --capture-pose-face --fullhd
```

The screenshot goes to the system temporary directory as `sabrina-bevy-pose-face.png`. Replace `--capture-pose-face` with another option to check a different view:

| Capture | What to look for |
|---|---|
| `--capture-pose-face`, `--capture-pose-face-sing` | Compare the resting face with an open vowel. Append `-left` to either option for the other side. |
| `--capture-pose-idle`, `--capture-pose-stroke` | Check the curls and braid at rest and during sustained swimming. |
| `--capture-demo` | Watch the hair settle as Sabrina stops swimming. |
| `--capture-credits`, `--capture-hr-credits`, `--capture-it-credits` | Check the greeting against the text. Watch the tail clear the backdrop and the swimmer pass behind the right column. |

For a sequence of numbered PNGs, use an empty output directory. Frame capture targets 15 fps and works with the demo, idle, stroke, singing face and credits scenes. This example records one song loop:

```sh
SABRINA_ASSETS="$PWD/assets" SABRINA_CAPTURE_FRAMES="$PWD/target/face-preview/song" \
  ./tools/run.sh --capture-pose-face-sing --fullhd
```

## Fish, jellyfish, reef and crystal

Use the character exporter for any fish or jellyfish. Replace `clownfish.blend` in the example with the file you edited. For the reef or crystal, use the corresponding exporter instead.

```sh
blender --background art/characters/clownfish.blend --python-exit-code 1 --python tools/blender/export_character.py
blender --background art/environments/reef_ruins.blend --python-exit-code 1 --python tools/blender/export_environment.py
blender --background art/props/ocean_crystal.blend --python-exit-code 1 --python tools/blender/export_prop.py
```

After changing a fish or the reef, regenerate the two lower-detail meshes for each asset. The game uses these files in `assets/render_lods/` at smaller screen sizes. They share the original textures, materials and skin.

```sh
blender --background --python-exit-code 1 --python tools/blender/export_render_lods.py
python3 tools/validate_render_lods.py
python3 tools/validate_models.py
```

### Model checklist

| Asset | Triangles | Bones | Actions |
|---|---:|---:|---|
| Sabrina | 76,302 | 75 | Nine gameplay actions and `Greeting` |
| Each of the 12 fish models | 7,800 | 6 | `Idle`, `Swim` |
| Jellyfish | 9,520 | 28 | `Pulse`, `Nibble`, `Drift` |
| Reef | 150,000 | — | — |
| Ocean crystal | 3,000 | — | — |

- Keep the armature’s `asset_id`, bone names and action names. Preserve normals, UVs, vertex colors and normalized weights with at most four joints per vertex.
- Blender uses Z-up and glTF uses Y-up. After export, Sabrina and fish face +X and jellyfish face +Z. The game scales Sabrina to 0.88.
- Each fish uses one material and six bones: `Root`, `Spine`, `Peduncle`, `Caudal`, `Fin_L` and `Fin_R`. On the jellyfish, keep translucent `Jelly_Skin` separate from opaque `Jelly_Face`.
- Sabrina’s limits are 78,000 triangles, 96 bones and 2K textures. Each fish can have up to 8,000 triangles and 512 px textures. The jellyfish and crystal are limited to 12,000 and 3,100 triangles respectively.

## UI artwork and music

Edit the interface SVGs in `assets/ui/reef/`. Run `python3 tools/export_bevy_ui.py` with ImageMagick installed to regenerate the PNGs.

The game plays Ogg files from `assets/audio/`. The [MIDI sources](../art/music/) include the 96 BPM exploration loop, the 144 BPM encounter loop and the short cue that plays when jellyfish arrive. To render them again on Debian or Ubuntu:

```sh
sudo apt install libfluidsynth3 fluid-soundfont-gm ffmpeg python3-venv
python3 -m venv target/music-env
target/music-env/bin/pip install -r tools/requirements-music.txt
target/music-env/bin/python -m tools.render_music \
  --soundfont /usr/share/sounds/sf2/FluidR3_GM.sf2
```

See the [asset license](../ASSET_LICENSE.md) for permissions and third-party notices.
