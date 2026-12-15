# Art workflow

Maintained Blender sources live in `art/`. They use packed textures and export to self-contained GLBs in `assets/`. Normal editing does not need the original high-poly inputs.

| Asset | Triangles | Bones | Clips |
|---|---:|---:|---|
| Sabrina | 76,302 | 75 | Idle, Swim, Turn_Left, Turn_Right, Sing, Wave, Hurt, Throw, Dive, Greeting |
| Each of 13 fish | 7,800 | 6 | Idle, Swim |
| Jellyfish | 9,520 | 28 | Pulse, Nibble, Drift |
| Reef | 150,000 | — | — |
| Ocean crystal | 3,000 | — | — |

## Edit and export

Edit the saved Blender source. Keep the armature's `asset_id`, bone names and action names. Export from the repository root:

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/export_character.py
blender --background art/environments/reef_ruins.blend --python-exit-code 1 --python tools/blender/export_environment.py
blender --background art/props/ocean_crystal.blend --python-exit-code 1 --python tools/blender/export_prop.py
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/validate_sabrina_rig.py
python3 tools/validate_models.py
```

Use the same character exporter for fish and jellyfish, changing the source filename. Exporters preserve saved artwork; they do not rebuild it. Commit the Blender source, GLB and affected generated files together.

Keep all 13 fish and the derived models in `assets/render_lods/`. They are runtime assets, not spare copies.

## Sabrina

The maintained model uses 27 packed images, a mermaid-specific rig and a 12% longer tail. The shoulder and upper back surface, fitted straps and wider neck live in the Blender source.

### Braid

`Sabrina_Groom` carries a fitted cap, parted fringe, midnight headband, side curls, fine hair cards and a tapered three-strand braid. Its 19,120 triangles include 1,328 for cards. To regenerate this mesh, its materials, weights and ten joints after fitting the head, run the following command. It overwrites manual edits to the groom.

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/build_sabrina_braid.py
```

The guides in `gathered`, `low_sweep` and `framing` use thousandths of a model unit in the head frame. Their fourth coordinate is the lock radius. The lower sweeps pass behind the loose curls, around the ears and into the nape. The cap, headband and curls use the portrait pivot and scale saved by the head builder.

The braid has its own centre line in `axis`. Its vertical span from the root to the last guide is 1.865 model units. Use `BRAID_LENGTH` to change this span and `BRAID_VOLUME` to vary the radius of the weave, tie and loose ends together. Keep the taper near the tie. Check the collision envelope in `braid_radius` in `hair.rs` after changing the width.

Keep U along the strands for anisotropic highlights. The opaque `Sabrina_Hair` uses a 2048px colour atlas and 1024px tangent-space normal map. The two-sided `Sabrina_Wisps` uses a 512px RGBA map with a 0.42 cutout in the GLB. In Bevy only those fine strands blend at 62% opacity to reduce aliasing as they shrink to subpixel widths.

### Face

The head is one closed skin with real eye sockets and lips, built by `build_sabrina_head.py`. Use `assets/ui/loading.jpg` for the overall proportions and `art/icons/app_icon.png` for the eyes, nose, cheeks and lips. The swept ear tips are an intentional fantasy detail.

| Part | Material | What it is |
|---|---|---|
| Skin | `Sabrina_Face` | Quads in rings around each eye opening and the mouth, a patch without a pole on the crown and a band of triangles onto the neck |
| Eyes, lashes, mouth, ears | `Sabrina_Features` | Eyeballs with painted irises and two catchlights each, upper lash lines, a mouth lining with upper teeth and separate pointed ear shells |
| Hairline | `Sabrina_Hair`, `Sabrina_Wisps` | The roots overlap the forehead and temples. Both materials belong to the separate groom and remain pinned to `Head` here. |

The lids continue from the cheek and brow loops and close over the eyeballs. The mouth pocket follows the two lip edges. They share positions at rest and separate as the jaw opens. Rain v3.4 served as a visual study of the socket, cheek and jaw transitions. The fitted head retains Sabrina’s facial loops and rig.

Keep `sabrina_portrait.npz` beside `sabrina.blend` when rebuilding. This authoring file comes from the upper portrait in the supplied `mermaid 3d model (2).glb`. Its two arrays hold the aligned half-face, averaged across the midline after correcting the head tilt. The `paint` array contains sRGB color and a coverage mask. Sample its pigment locally at the eyes, cheeks and nose. Fade out the cheek sample before the silhouette, eyelids and mouth. The fine texture comes from a clear patch of cheek with the broad shading removed. Use averaged swatches from inside each lip to keep the painted mouth line off the moving geometry.

The `relief` array stores smoothed depth differences from the previous face in units of 0.00001 model units. Its effect tapers off at the eyes, lips and neck. Apply it only to the base geometry generated by the script. The neck below the join is already fitted in the Blender source.

The game reads the baked mesh and complexion texture from the GLB. The portrait file and the original study are unnecessary at runtime.

Compare the face straight on in the Head bone’s rest frame. The levelled study has a half-width of about 0.178 at the cheekbone (height 1.600), 0.139 beside the mouth (1.500) and 0.088 at the jaw (1.450). Measure the skin alone, excluding the ears and hair. `facial_planes` fits this outline and the depth of the lips and chin. It transforms the skin, eyes and mouth interior together for every expression.

The portrait scale of 1.17 applies around the upper neck and fades out at the 52 attachment points. The skin spans 0.528 at its widest point. Crown to chin measures about 0.690 bare and 0.787 with hair. The fingertip span in the rest pose is 6.93 bare head heights. Compare the study in the unscaled head frame, and the full silhouette with the scale applied.

The wider upper neck and fitted necklace live in the maintained source. The neck uses a cylindrical UV band on the body skin map, with the cut at the nape. The head builder samples this band along the 52 shared positions to match the skin colour. Keep the boundary fixed when adjusting the facial planes. Check both sides of the throat in the game close-up after repainting.

`fair_skin` smooths the cheek, nose and jaw along quad edges, preserving the lid and lip rims. It applies the same displacement to all shape keys. After a change to the fit, rebuild the head first and then the groom.

Select `Sabrina_Surface` in Blender and open Object Data Properties → Shape Keys. The 14 `Sculpt / ` sliders range from −1 to 1. They adjust the jaw, chin, cheeks, nose, lids, lips, mouth corners, brow height and ear tips. Save these settings in the source file. The exporter applies unmuted offsets to a temporary copy of the basis and the four expressions. Only the four expressions remain animatable in the game.

To rebuild the base form and reset the sculpt controls, edit the script and run it against the saved source. It replaces the head it built before, so move hand edits you want to keep into the script. Hair, neck, rig and actions are left alone.

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/build_sabrina_head.py
```

| To change | Edit |
|---|---|
| Skull, jaw, cheeks, nose, brow ridge | `skin`, a blend of spheres, ellipsoids and capsules in the Head bone's frame |
| Cheek contour and ear folds | `facial_planes` and `pointed_ear`, mirrored across the head |
| Eye size, lid curves, gaze | `EYE_WIDTH`, `eyelid_curves`, `IRIS`, `GAZE` |
| Lip outline and fullness | `lip_rings` |
| Mesh density | `COLUMNS` and `ROWS`. Update `EYE_CELLS` and `MOUTH_CELLS` if the rows or columns before them change. |
| Expressions | `expressions` |
| Skin tones, blush, brows, lips | `paint` |
| Iris and lash colors | `eyeball`, `lashes` |

The underside of the hair part sits inside the rounded forehead. Preserve this fit when adjusting the crown. The upper neck in the saved source tapers from the shoulders and flares gently below the ears. Its 52 boundary positions supply the weights, normals and skin colors for the join.

Run a hairless clay review for every revision. Inspect the front, both profiles, and the rear before judging the paint. Check the head size, throat, nape and shoulder slope in the wider `shoulders-*` renders. The `body-*` renders show the complete silhouette from the front, back and side. The script hides the separate groom, applies a clay material and renders the rest pose, smile and strongest gameplay vowel from the front, in strict profile, in three-quarter view and from a low three-quarter angle. The `join-*` renders show the neck from both sides and behind the ears. A second set moves the key light across the resting face.

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/render_face_clay.py -- target/face-preview/clay
```

Check the lower lid as the cheek lifts, the curve into the side of the nose and the hollow below the lower lip. Compare the same expression under game lighting before changing its proportions.

`body_detail` samples the fine color variation inside the shoulder island of `Sabrina_Part_3`. If that atlas changes, check the sample patch before regenerating. The face inherits roughness and specular settings from the same material. The jaw blends toward the actual neck texels along the seam.

The skin's paint is the top-left square of the packed `Sabrina_Complexion` image. It unwraps as a disc centred on the nose, with the scalp squeezed into the rim. The remaining area is reserved. The groom has its own atlas. Body skin is deeper in tone than it appears in play because the game adds warm fill light. Match new face colors to the neck in a capture, not in Blender.

The game blends the four relative shape keys on `Sabrina_Surface` in `expression_weights` in `src/sabrina/src/assets.rs`. Keep their order.

| Key | Check at full weight |
|---|---|
| `Blink` | The upper lids close over the lower lids and hide the eyes, at rest and while smiling or singing. |
| `SoftSmile` | The cheeks and lower lids rise as the mouth corners lift. Both lip edges stay in contact. |
| `Singing` | The lower jaw pivots below the ears. The corners draw inward as the lips part and the upper teeth stay fixed. |
| `Wonder` | The brows and upper lids lift slightly. |

The greeting blends in 16.5% of the jaw opening from `Singing` after the cheeks begin to rise. The idle smile keeps the jaw closed. The game also blends `Singing` with `SoftSmile` to shape each vowel. The timing in `song_pose` follows the playback position of `assets/audio/siren_song.ogg`. If the audio changes, update the phrase keys and loop duration in `src/sabrina/src/assets.rs`. To inspect one loop at 15 fps, use an empty frame directory. The capture advances the expression on the simulation clock and keeps the camera fixed.

```sh
SABRINA_CAPTURE_FRAMES="$PWD/target/face-preview/song" ./tools/run.sh --capture-pose-face-sing --fullhd
```

For a freshly exported model, set `SABRINA_ASSETS="$PWD/assets"` in the environment of each capture command to bypass the copy embedded in the binary. Compare `./tools/run.sh --capture-pose-face --fullhd` with `./tools/run.sh --capture-pose-face-sing --fullhd` for close-ups at the gameplay camera angle. Append `-left` to either capture name to check the opposite side. The single singing still holds the first open vowel at 76% of the authored jaw travel. At rest and while singing, the game adds a small lift and turn through the neck and head in `correct_bones`. During the credits wave, the neck and head turn toward the viewer and ease back before the spin. Keep these turns out of the facial shape keys. Use `./tools/run.sh --capture-hr-credits --fullhd` to check the smile under game lighting.

Both eyes share one gaze, mirrored across the face, and their catchlights sit on the same side of each pupil. The eyeballs do not move in any shape key. Vertex colors define the dark iris rim, radial fibers and shadow from the upper lid. The upper lashes ride the lid and tip downward as it closes. The lower lashes and waterline are painted along the lower lid curve and move with the cheek during a smile.

On `Sabrina_Face`, keep the blue component of vertex color at 1 on dry skin. The lip and eyelid rings grade down to 0.88 and 0.90 respectively. The shader uses that subtle warm tint to lower roughness and strengthen reflections as the face turns. Keep these values on the moving rings so highlights follow a smile or blink. This uses the existing material and draw call.

The head and neck meet at a loop under the chin and round the nape. Vertices on the loop are duplicated, with the same bone weights and normals on both sides. Expression offsets taper to zero there. Check the profile during `Sing` and the head turn in `Greeting`.

### Skin and accessories

The face, torso and arms (`Sabrina_Face` and `Sabrina_Part_3` through `Sabrina_Part_5`) use the painted base color with a constant roughness near 0.8. The original metallic and roughness maps produce bright patches on the neck and shoulders. The shells on `Sabrina_Part_6` retain a weaker normal map for the ridges.

The alpha channel of the active `Color` attribute controls reflected light on opaque skin in `assets/shaders/tail.wesl`. It is one across the face and fades to zero under the hair. The fill warms toward grazing angles. Within `Sabrina_Features`, reserve alpha 0.44 for the eyeballs. The shader uses it to give them a smoother, more reflective surface and neutral fill in the same draw call. The mouth interior and teeth take 0.10, and the lashes take zero. Match the neck across the loop under the chin. RGB holds the iris, lip and trim colors. Export with the active color layer so glTF retains alpha even on opaque surfaces.

Use `assets/ui/loading.jpg` for the costume. Select `Sabrina_Trim` on `Sabrina_Surface` to edit the beaded shoulder straps, paired pearl strands at the sides, the two lower loops of 26 pearls each, gold chain and ivory crescent. Their colors use the `Color` corner attribute. Fit each shoulder strand to the high point of its shell and follow the skin up to the shoulder. Blend bone weights from the adjacent surface, then check the fit in profile during `Dive` and `Greeting`.

Each pearl under the shells is a separate connected piece. In Edit Mode use Select Linked over one bead and keep its weights uniform so it stays round. The skin beneath the strands overlaps the torso at the edges. Inspect the join in profile while bending the torso. Check the pearls at game scale in the idle and credits captures before adjusting their size or spacing.

### Rig and poses

Edit this source directly. `rig_sabrina.py` is a model-specific import and repair tool, not a general auto-rigger. Do not rerun a full import over hand-edited artwork.

Preserve the hand-shaped inner elbows and the filled areas across the upper back, nape and shoulders in the Blender source. The Shoulder bones follow the upper arms and cancel 48% of their axial twist at the shoulder cap. Their influence fades out before the elbow. Both Shoulder and Elbow are skin supports outside the chain that positions the hands.

Keep the softened palm normals and the local UV corrections on the left thumb and right fingers. Check both palms with the idle pose lit from above, then inspect the backs of the hands in the rest pose.

Targeted options are available when needed:

| Option | Purpose |
|---|---|
| `--actions-only` | Replace all ten generated actions |
| `--greeting` | Rebuild only the six-second Greeting action for the credits |
| `--swimming-poses` | Replace Idle, Swim, Turn_Left, Turn_Right and Dive |
| `--swimmer-arms` | Apply or update the arm profile once per version. Version 3 rounds the lower biceps and softens the forearm taper for side views and turns. Joint positions and animation stay unchanged. |
| `--repair-elbows` | Add elbow supports without replacing existing action channels |
| `--repair-arms` | Update torso/arm weights and actions |
| `--refine-silhouette` | Apply the recorded silhouette changes and refresh actions |

Back up edited actions before replacing them. Run options against the saved source:

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 \
  --python tools/blender/rig_sabrina.py -- --swimming-poses
```

## Animation and contacts

Clips animate in place. The simulation owns movement, turning and collision.

The credits play `Greeting` from 10 to 16 seconds on each pass. Its four swim strokes match the glide at both ends. Edit the arm keys in `greeting_arm` in seconds from the start of the clip. The right palm waves first, then the hands draw in at the fastest point of the turn around frame 132. The route, spin and smile timing live in `presentation.rs`. Keep this presentation clip outside the nine gameplay contact tracks. Run `./tools/run.sh --capture-hr-credits` to check the close pass with the Croatian text.

The reading screens use an orthographic camera at Z = 36. Apply the same depth scale to the swimmer and the school. Keep the opaque backdrop and distant silhouettes behind the full tail at the deepest bend. On the way out Sabrina should pass below the right lintel and behind its column. To inspect the entire loop at 15 fps, set `SABRINA_CAPTURE_FRAMES` to an empty output directory when running the credits capture.

Keep the crystal release at frame 33 of the 48-frame Throw action, authored at 30 FPS. Casting corrections and exported contacts share the same 30-degree presentation yaw.

Character export writes `sabrina.contacts.json` and regenerates `generated_contacts.rs`. Re-export after changing actions or contact geometry; do not edit generated Rust manually.

```sh
python3 tools/export_rust_contacts.py --check
```

Keep the rest axes from Root through Head aligned. In `hair.rs`, `HairMotion::sample` tracks turns, rolls, changes in velocity and head rotation. `Water::target` combines the traveling current with drag so the ten springs settle gradually after a stroke. `Water::orientation` adds head rotation and tail lift. `Torso::keep_clear` tests the midpoint and end of each link against the shoulder, waist and moving upper tail while preserving length. Only the game runs these springs. Check the loose ends in `--capture-pose-stroke` and `--capture-pose-idle` after checking the rest pose in Blender.

Check the transition from swimming to a stop in `--capture-demo`. For a close view of the curls and a full crystal orbit, set `SABRINA_CAPTURE_FRAMES` to an empty directory and run `./tools/run.sh --capture-pose-idle`. Use `--capture-pose-stroke` for sustained swimming. Held poses do not advance the springs.

The rig validator checks deformation, hand travel, cast reach and loop continuity. Elbow thickness must remain within 5% of rest in both cross-section dimensions.

## LODs

After changing fish or reef geometry:

```sh
blender --background --python tools/blender/export_render_lods.py
python3 tools/validate_render_lods.py
```

This creates two smaller meshes per asset without changing the source. LODs share the base textures, materials and skin. Regeneration is manual; there is no source-hash tracking.

## Keep these contracts

- glTF converts Blender Z-up to Y-up. Sabrina and fish face +X; jellyfish face +Z. Sabrina's runtime scale is 0.88.
- Preserve `Hand_R`, six connected tail joints, finger and fin chains, and the four [facial morphs](#face) in order. Only `Sabrina_Face` and `Sabrina_Features` may move in them.
- Keep the two groom primitives and export tangents. Pin the scalp to `Head` and preserve the connected `Hair_0_1` through `Hair_0_10` chain. Leave facial morphs and baked motion off the groom.
- Fish use `Root`, `Spine`, `Peduncle`, `Caudal`, `Fin_L` and `Fin_R`, with one material surface each.
- Keep `Jelly_Skin` and `Jelly_Face` separate. Only the skin is translucent.
- Preserve normals, UVs, vertex colors and normalized weights, with no more than four joint influences per vertex.
- Sabrina's limits are 78K triangles, 96 bones and 2K textures. Fish textures are limited to 512px; the crystal stays below 3,100 triangles.

Check materials, deformation and hair motion in the game, not just Blender. Use captures for close-ups and encounter views.

UI SVG sources live in `assets/ui/reef/`. Export runtime PNGs with `python3 tools/export_bevy_ui.py`; this requires ImageMagick.
