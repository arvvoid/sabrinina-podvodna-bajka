# Art workflow

Maintained Blender sources live in `art/`. They use packed textures and export to self-contained GLBs in `assets/`. Normal editing does not need the original high-poly inputs.

| Asset | Triangles | Bones | Clips |
|---|---:|---:|---|
| Sabrina | 77,985 | 90 | Idle, Swim, Turn_Left, Turn_Right, Sing, Wave, Hurt, Throw, Dive, Greeting |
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

The maintained model uses 27 packed images. The inner curls on `Sabrina_Groom` reuse clean blonde strands from the same texture atlas. Preserve their overlapping UV islands. Restoring the original mapping brings back a dark patch behind the shoulders. To inspect the underside, hide `Sabrina_Surface` and view the hair from the front in Material Preview.

The model has a mermaid-specific rig and a 12% longer tail. Torso proportions are unchanged.

### Face

Run the clay review from the project root to inspect the face before judging the paint. The script hides the separate groom, overrides materials in memory and renders the rest pose, smile and strongest gameplay vowel from the front, in strict profile, in three-quarter view and from a low three-quarter angle. A second set moves the key light across the resting face. Some hairline geometry is part of the face mesh. The open scalp in this diagnostic view is normally covered by the groom.

```sh
blender --background art/characters/sabrina.blend --python-exit-code 1 --python tools/blender/render_face_clay.py -- target/face-preview/clay
```

Check the lower lid as the cheek lifts, the curve into the side of the nose and the hollow below the lower lip. Compare the same expression under game lighting before changing its proportions.

For skin, brows, eyelids and lips, paint on the packed `Sabrina_Complexion` image in `Sabrina_Face`. The original hair atlas still contains the old eye and lip paint. Keep it separate. The face uses custom normals for the transition from the nose to the cheeks. Check both three-quarter views under the same light and use `./tools/run.sh --capture-pose-idle --fullhd` to catch hard shadows beside the mouth.

Edit the four relative shape keys on `Sabrina_Surface` in this order. The game blends them in `expression_weights` in `src/sabrina/src/assets.rs`.

| Key | Check at full weight |
|---|---|
| `Blink` | Both upper lids meet the lower lids and the blue irises disappear. |
| `SoftSmile` | Both mouth corners and the cheeks lift together. |
| `Singing` | The chin follows the lower lip down and slightly back as the lips part. |
| `Wonder` | The brows and upper lids lift slightly. |

The extra topology around the eye sockets, nose, lips and chin gives the face its profile. Keep the rounded eyelids and the separate curves of the upper lip, lower lip and chin when simplifying the mesh. Check both side views at rest, mid-blink and while singing.

Compare `./tools/run.sh --capture-pose-face --fullhd` with `./tools/run.sh --capture-pose-face-sing --fullhd` for close-ups at the gameplay camera angle. Append `-left` to either capture name to check the opposite side. The singing pose holds the widest gameplay vowel at 78% of the authored jaw travel. At rest and while singing, the game adds a small lift and turn through the neck and head in `correct_bones`. Keep that turn out of the facial shape keys.

Select the `Sabrina_Features` material slot to edit the irises, highlights, upper lashes and inner lip line. These use the `Color` corner attribute and follow the skin in every shape key. When sculpting `Sabrina_Face`, check the details from the side and at half weight for gaps or clipping. Keep the hairline pinned and save all four weights at zero. Use `./tools/run.sh --capture-hr-credits --fullhd` to check the smile under game lighting.

When adjusting the gaze, move each iris and its two highlights together. Keep the highlights on the same side of each pupil. Check the upper lash line with the eyes open, half closed and fully closed.

Keep the middle of the smile gently rounded. Check that the inner lip line follows the face without disappearing into the lower lip at half and full `Singing` weight. The face and neck share a seam under the chin. Match the bone weights on both sides and taper expression offsets to zero at the seam. Check the profile during `Sing` and the head turn in `Greeting`.

### Skin and accessories

The face, torso and arms (`Sabrina_Face` and `Sabrina_Part_3` through `Sabrina_Part_5`) use the painted base color with a constant roughness near 0.8. The original metallic and roughness maps produce bright patches on the neck and shoulders. The shells on `Sabrina_Part_6` retain a weaker normal map for the ridges.

The alpha channel of the active `Color` attribute controls warm fill light on opaque skin in `assets/shaders/tail.wesl`. Keep it at one across the face and fade it to zero where the mesh joins the groom. Match the neck across the split under the chin. RGB holds the iris, lip and trim colors. Export with the active color layer so glTF retains alpha even on opaque surfaces.

Use `assets/ui/loading.jpg` for the three-quarter profile and costume. Select `Sabrina_Trim` on `Sabrina_Surface` to edit the beaded shoulder straps, paired pearl strands at the sides, the two lower loops of 26 pearls each, gold chain and ivory crescent. Their colors use the `Color` corner attribute. Fit each shoulder strand to the high point of its shell and follow the skin up to the shoulder. Blend bone weights from the adjacent surface, then check the fit in profile during `Dive` and `Greeting`.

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
| `--hair-roots` | Smooth scalp weights at the temples and nape while keeping the hairline pinned |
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

Keep the rest axes from Root through Head aligned. In `hair.rs` the first link of each chain keeps its scalp pivot while compensating for the head and neck rotations. Set the swimming and settled curves in `rest_pitch` and the speed response and traveling wave in `target_angle`. The middle links lift as needed for the current back bend (`clearance`) and tail curl (`HairBone::rotation`).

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
- Preserve `Hand_R`, six connected tail joints, finger and fin chains, and the four [facial morphs](#face) in order.
- Hair stays one opaque surface with exported tangents. Pin scalp vertices to `Head` and preserve the five hair chains. Do not add facial morphs or baked hair animation; secondary motion runs in-game.
- Fish use `Root`, `Spine`, `Peduncle`, `Caudal`, `Fin_L` and `Fin_R`, with one material surface each.
- Keep `Jelly_Skin` and `Jelly_Face` separate. Only the skin is translucent.
- Preserve normals, UVs, vertex colors and normalized weights, with no more than four joint influences per vertex.
- Sabrina's limits are 78K triangles, 96 bones and 2K textures. Fish textures are limited to 512px; the crystal stays below 3,100 triangles.

Check materials, deformation and hair motion in the game, not just Blender. Use captures for close-ups and encounter views.

UI SVG sources live in `assets/ui/reef/`. Export runtime PNGs with `python3 tools/export_bevy_ui.py`; this requires ImageMagick.
