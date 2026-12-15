# SPDX-License-Identifier: Apache-2.0
"""Review Sabrina's sculpt and facial keys in neutral light, without saving the scene."""

import math
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

output = Path(sys.argv[sys.argv.index("--") + 1])
output.mkdir(parents=True, exist_ok=True)
scene = bpy.context.scene
body = bpy.data.objects["Sabrina_Surface"]
rig = body.find_armature()
rig.data.pose_position = "REST"
for obj in scene.objects:
    if obj.type in {"MESH", "LIGHT"} and obj != body:
        obj.hide_render = True

clay = bpy.data.materials.new("Review clay")
clay.use_nodes = True
shader = clay.node_tree.nodes["Principled BSDF"]
shader.inputs["Base Color"].default_value = (0.45, 0.45, 0.45, 1)
shader.inputs["Roughness"].default_value = 0.83
bpy.context.view_layer.material_override = clay
scene.world = bpy.data.worlds.new("Review background")
scene.world.color = (0.055, 0.055, 0.055)
scene.render.engine = "CYCLES"
scene.cycles.samples = 8
scene.cycles.use_denoising = True
scene.render.use_persistent_data = True
scene.render.resolution_x = scene.render.resolution_y = 512
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "PNG"

# Align with the tilted head in the bind pose, independent of the playback frame.
head = rig.data.bones["Head"]
up = (rig.matrix_world.to_3x3() @ (head.tail_local - head.head_local)).normalized()
right = (body.matrix_world.to_3x3() @ Vector((0, 1, 0))).normalized()
front = right.cross(up).normalized()
center = body.matrix_world.translation + up * 1.65 + front * 0.07
bpy.ops.object.camera_add()
camera = bpy.context.object
camera.data.type = "ORTHO"
camera.data.ortho_scale = 1.04
scene.camera = camera
bpy.ops.object.light_add(type="AREA")
key = bpy.context.object
key.data.shape = "DISK"
key.data.size = 3.5
key.data.energy = 650


def radial(degrees):
    angle = math.radians(degrees)
    return front * math.cos(angle) + right * math.sin(angle)


def render(name, yaw, light, elevation=0):
    pitch = math.radians(elevation)
    axis = radial(yaw) * math.cos(pitch) + up * math.sin(pitch)
    horizontal = up.cross(axis).normalized()
    camera.location = center + 4 * axis
    camera.rotation_euler = Matrix((horizontal, axis.cross(horizontal), axis)).transposed().to_euler()
    key.location = center + 3 * radial(light) + 2 * up
    key.rotation_euler = (center - key.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.filepath = str(output / f"{name}.png")
    bpy.ops.render.render(write_still=True)


keys = body.data.shape_keys.key_blocks
for label, smile, singing in [("rest", 0, 0), ("smile", 0.9, 0.165), ("sing", 0.07, 0.78)]:
    keys["Blink"].value = keys["Wonder"].value = 0
    keys["SoftSmile"].value = smile
    keys["Singing"].value = singing
    for view, angle in [("front", 0), ("quarter", -53), ("profile", -90)]:
        render(f"{label}-{view}", angle, -32)
    render(f"{label}-low", -54, -32, elevation=-16)
    if label == "rest":
        for angle in (-135, 135, 180, 90, 53):
            render(f"join-{angle}", angle, angle - 40, elevation=-8)
        for angle in (-70, 0, 70):
            render(f"light-{angle}", 0, angle)

# Check the throat, collarbones and shoulder slope with the hair still hidden.
keys["SoftSmile"].value = keys["Singing"].value = 0
center = body.matrix_world.translation + up * 1.19 + front * 0.05
camera.data.ortho_scale = 2.14
for angle in (0, -55, 90, -90, 180):
    render(f"shoulders-{angle}", angle, angle - 40)


# Review the entire silhouette in the same frame and neutral light.
scene.render.resolution_y = 1180
scene.render.resolution_x = 944
camera.data.ortho_scale = 6.70
center = body.matrix_world.translation - up * 1.08 + front * 0.08
render("body-front", 0, -38)
render("body-back", 180, 143)
scene.render.resolution_x = 579
render("body-side", -90, -56)
