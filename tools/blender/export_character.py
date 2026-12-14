# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Export the opened, artist-edited .blend; never regenerate its geometry or keys.
Usage: blender --background art/characters/sabrina.blend --python tools/blender/export_character.py
"""

import sys
from pathlib import Path

import bpy

ROOT = Path(__file__).resolve().parents[2]
rigs = [o for o in bpy.context.scene.objects if o.type == "ARMATURE"]
if len(rigs) != 1:
    raise RuntimeError("Expected one character armature in this source file.")
rig = rigs[0]
asset = rig.get("asset_id")
if not asset or not asset.replace("_", "").isalnum():
    raise RuntimeError("Armature needs a valid asset_id property.")
objects = [
    o
    for o in bpy.context.scene.objects
    if o.type == "MESH"
    and any(m.type == "ARMATURE" and m.object == rig for m in o.modifiers)
]
if not objects:
    raise RuntimeError("No skinned meshes found.")
bpy.ops.object.select_all(action="DESELECT")
rig.select_set(True)
for obj in objects:
    obj.select_set(True)
bpy.context.view_layer.objects.active = rig
output = ROOT / "assets/models" / f"{asset}.glb"


def bake_sculpt_controls(body):
    """Apply the artist's shape offsets equally to the rest mesh and all four expressions."""
    import numpy as np

    mesh = body.data
    keys = mesh.shape_keys.key_blocks
    delta = np.zeros(3 * len(mesh.vertices), dtype=np.float32)
    coords = np.empty_like(delta)
    basis = np.empty_like(delta)
    keys[0].data.foreach_get("co", basis)
    controls = [key.name for key in keys if key.name.startswith("Sculpt / ")]
    for name in reversed(controls):
        key = keys[name]
        if not key.mute and key.value:
            key.data.foreach_get("co", coords)
            delta += key.value * (coords - basis)
        body.shape_key_remove(key)
    if np.any(delta):
        for key in keys:
            key.data.foreach_get("co", coords)
            key.data.foreach_set("co", coords + delta)
        mesh.vertices.foreach_set("co", basis + delta)
        mesh.update()


# Keep authoring controls in the Blender source and the original expression order in glTF.
if asset == "sabrina":
    body = bpy.data.objects["Sabrina_Surface"]
    source_mesh = body.data
    active_key = body.active_shape_key_index
    body.data = source_mesh.copy()
try:
    if asset == "sabrina":
        bake_sculpt_controls(body)
    bpy.ops.export_scene.gltf(
        filepath=str(output),
        export_format="GLB",
        # Preserve the skin lighting mask in COLOR_0.a on opaque materials.
        export_vertex_color="ACTIVE" if asset == "sabrina" else "MATERIAL",
        use_selection=True,
        export_animations=True,
        export_animation_mode="ACTIONS",
        export_anim_single_armature=True,
        export_skins=True,
        export_tangents=asset == "sabrina",
        export_optimize_animation_keep_anim_armature=asset != "sabrina",
        export_def_bones=True,
        export_force_sampling=True,
        export_frame_range=False,
        export_frame_step=1,
        export_morph=True,
        export_extras=True,
        export_yup=True,
        export_materials="EXPORT",
        export_cameras=False,
        export_lights=False,
    )
finally:
    if asset == "sabrina":
        temporary = body.data
        body.data = source_mesh
        body.active_shape_key_index = active_key
        bpy.data.meshes.remove(temporary)
print("EXPORTED ARTIST SOURCE", output)

if asset == "sabrina":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from export_sabrina_contacts import export_contacts

    export_contacts(rig)
