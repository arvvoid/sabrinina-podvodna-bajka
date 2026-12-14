# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Check evaluated skin deformation in the maintained Blender source.

blender --background art/characters/sabrina.blend --python-exit-code 1 \
    --python tools/blender/validate_sabrina_rig.py
"""

import math

import bpy
import numpy as np
from mathutils import Quaternion, Vector
from mathutils.bvhtree import BVHTree

CLIPS = ("Idle", "Swim", "Turn_Left", "Turn_Right", "Sing", "Wave", "Hurt", "Throw", "Dive", "Greeting")


def check_hair_roots(rig, body, groom):
    """Keep the scalp rigid on the head and the braid free below the nape."""
    chain = ("Head", "Neck", "Chest", "Spine", "Root")
    for child, parent in zip(chain, chain[1:]):
        bone = rig.data.bones[child]
        assert bone.parent.name == parent
        assert np.allclose(bone.matrix_local.to_3x3(), bone.parent.matrix_local.to_3x3(), atol=1e-5)
    braid = [rig.data.bones[f"Hair_0_{i}"] for i in range(1, 11)]
    assert {b.name for b in rig.data.bones if b.name.startswith("Hair_")} == {b.name for b in braid}
    skull = rig.data.bones["Head"]
    assert braid[0].parent == skull, "The braid must start on the head"
    for parent, child in zip(braid, braid[1:]):
        assert child.parent == parent and (child.head_local - parent.tail_local).length < 1e-5, (
            f"Disconnected braid link {child.name}"
        )

    # The new cap overlaps the skull. The face no longer contains painted
    # fringe triangles with coincident vertices at the hairline.
    built = body.data.attributes["head_build"].data
    assert all(
        built[f.index].value for f in body.data.polygons
        if body.data.materials[f.material_index].name == "Sabrina_Face"
    ), "Old fringe remains on the face"
    mesh = groom.data
    to_rig = rig.matrix_world.inverted() @ groom.matrix_world
    points = np.array([tuple(to_rig @ v.co) for v in mesh.vertices])
    up = (skull.tail_local - skull.head_local).normalized()
    front = Vector((0, 1, 0)).cross(up).normalized()
    relative = points - np.array(skull.head_local)
    height = relative @ np.array(up)
    crown = height > 0.5 * skull.length
    temples = (height > 0) & (relative @ np.array(front) > 0.1)
    head = groom.vertex_groups["Head"].index
    pins = np.array([sum(g.weight for g in v.groups if g.group == head) for v in mesh.vertices])
    assert crown.any() and temples.any() and np.all(pins[crown | temples] > 0.999), (
        "Scalp, hairline and temple strands must stay pinned to Head"
    )
    tip = groom.vertex_groups[braid[-1].name].index
    assert any(g.group == tip and g.weight > 0.5 for v in mesh.vertices for g in v.groups), (
        "The free end must move with the final braid joint"
    )
    for edge in mesh.edges:
        a, b = edge.vertices
        distance = (mesh.vertices[a].co - mesh.vertices[b].co).length
        assert abs(pins[a] - pins[b]) <= 8 * distance + 1e-5, "Abrupt scalp weight change"


def check_jaw_seam(body):
    """Split vertices under the chin must follow the same bones and expressions."""
    mesh = body.data
    face, neck = {}, {}
    surfaces = {"Sabrina_Face": face, "Sabrina_Part_3": neck}
    for polygon in mesh.polygons:
        points = surfaces.get(mesh.materials[polygon.material_index].name)
        if points is not None:
            for i in polygon.vertices:
                points.setdefault(tuple(mesh.vertices[i].co), set()).add(i)

    seam = face.keys() & neck.keys()
    assert len(seam) == 52, "The jaw and neck no longer meet along the full seam"
    for position in seam:
        indices = face[position] | neck[position]
        weights = {
            tuple(sorted((g.group, round(g.weight, 6)) for g in mesh.vertices[i].groups if g.weight))
            for i in indices
        }
        assert len(weights) == 1, "Mismatched skin weights under the chin"
        for key in mesh.shape_keys.key_blocks:
            assert all(tuple(key.data[i].co) == position for i in indices), f"{key.name} moves the neck"


def check_head_surface(mesh):
    """Detect overlapping skin behind the ears, at the neck and around the lips."""
    owned = mesh.attributes["head_build"].data
    up = Vector((math.cos(math.radians(35)), 0, math.sin(math.radians(35))))
    # Collapse the export splits at the UV and material boundaries for this check.
    vertices = {}
    faces = []
    for polygon in mesh.polygons:
        material = mesh.materials[polygon.material_index].name
        if material == "Sabrina_Part_3":
            if polygon.center.dot(up) < 1.235:
                continue
        elif material != "Sabrina_Face" or not owned[polygon.index].value:
            continue
        face = []
        for i in polygon.vertices:
            point = tuple(round(v, 6) for v in mesh.vertices[i].co)
            face.append(vertices.setdefault(point, len(vertices)))
        faces.append(face)
    tree = BVHTree.FromPolygons(list(vertices), faces)
    for i, j in tree.overlap(tree):
        if i < j and set(faces[i]).isdisjoint(faces[j]):
            raise AssertionError(f"Intersecting head or neck skin at faces {i} and {j}")


def blend(mesh, **weights):
    """Vertex positions with the given shape key weights applied."""
    keys = mesh.shape_keys.key_blocks
    rest = np.array([v.co[:] for v in keys["Basis"].data])
    pose = rest.copy()
    for name, weight in weights.items():
        pose += weight * (np.array([v.co[:] for v in keys[name].data]) - rest)
    return pose


def skin_tree(mesh, pose):
    faces = [tuple(f.vertices) for f in mesh.polygons
             if mesh.materials[f.material_index].name == "Sabrina_Face"]
    return BVHTree.FromPolygons(pose, faces)


def hidden(skin, pose, indices, front):
    """Which of the given vertices have skin between them and a viewer in front."""
    covered = []
    for i in indices:
        hit, _, _, distance = skin.ray_cast(Vector(pose[i]) + front, -front)
        covered.append(hit is not None and distance < 0.9999)
    return np.array(covered)


def check_eyes(mesh, eyes, lashes, irises, front):
    """Lids must close over the whole eye, and lashes must follow them."""
    rest = blend(mesh)
    rest_skin = skin_tree(mesh, rest)
    wide = blend(mesh, Wonder=1)
    wide_skin = skin_tree(mesh, wide)
    for side in (-1, 1):
        iris = irises[rest[irises, 1] * side > 0]
        covered = hidden(rest_skin, rest, iris, front)
        assert len(iris) and covered.mean() < 0.4, "Lids cover the iris at rest"
        assert hidden(wide_skin, wide, iris, front).sum() <= covered.sum(), "Wonder must not narrow the eye"
    # Blinks land on the idle smile, the greeting and a sung note.
    for weights in ({}, {"SoftSmile": 0.32}, {"SoftSmile": 0.9}, {"SoftSmile": 0.07, "Singing": 0.78}):
        pose = blend(mesh, Blink=1, **weights)
        assert hidden(skin_tree(mesh, pose), pose, eyes, front).all(), f"Eye shows through closed lids {weights}"
    for weights in (
        {"Blink": 0.5}, {"Blink": 1}, {"SoftSmile": 0.9, "Wonder": 0.3}, {"Wonder": 1},
        {"Blink": 1, "SoftSmile": 0.07, "Singing": 0.78},
    ):
        pose = blend(mesh, **weights)
        skin = skin_tree(mesh, pose)
        gap = np.array([skin.find_nearest(Vector(pose[i]))[3] for i in lashes])
        # Half of each lash line is its root along the lid; the tips may overhang the eye.
        assert np.median(gap) < 0.004 and gap.max() < 0.03, f"Lashes left the lid {weights}"


def check_mouth(mesh, mouth, front):
    """The inside of the mouth hangs from the lips and never shows through the skin."""
    rest = blend(mesh)
    # Closed lips touch, so one position can belong to the upper and the lower lip.
    twins = {}
    for f in mesh.polygons:
        if mesh.materials[f.material_index].name == "Sabrina_Face":
            for i in f.vertices:
                twins.setdefault(tuple(rest[i]), set()).add(i)
    rim = np.array([tuple(rest[i]) in twins for i in mouth])
    assert rim.sum() >= 16, "Mouth interior must share the line where the lips meet"
    # The upper and lower rims share positions until the jaw opens.
    # Even a subpixel gap can expose isolated bright tooth pixels in game.
    contacts = {}
    for i in mouth[rim]:
        contacts.setdefault(tuple(rest[i]), []).append(i)
    pairs = [indices for indices in contacts.values() if len(indices) == 2]
    assert len(pairs) * 2 + 2 == rim.sum(), "Only the two lip corners may be unpaired"
    idle = blend(mesh, SoftSmile=0.32)
    assert np.max(np.abs(np.diff(idle[pairs], axis=1))) < 1e-6, "Idle smile separates the lips"
    # Idle, greeting, transition into song and full singing.
    for smile, sing, wonder in (
        (0.25, 0, 0), (0.9, 0, 0.3), (0.95, 0.165, 0.3), (0.15, 0.55, 0.3),
        (0.15, 0.55, 0), (0.07, 0.78, 0), (0, 1, 0),
    ):
        pose = blend(mesh, SoftSmile=smile, Singing=sing, Wonder=wonder)
        for i in mouth[rim]:
            lip = pose[sorted(twins[tuple(rest[i])])]
            assert np.abs(lip - pose[i]).max(1).min() < 1e-5, f"Mouth detached at vertex {i}"
        skin = skin_tree(mesh, pose)
        for i in mouth[~rim]:
            # Skin close behind a vertex and facing the viewer means the vertex has come out in front.
            hit, normal, _, distance = skin.ray_cast(Vector(pose[i]), -front, 0.1)
            assert hit is None or normal.dot(front) < 0 or distance < 0.001, f"Mouth interior shows at vertex {i}"


def check_smile(mesh, up, front):
    """The smile should lift each cheek and narrow the eye from below."""
    indices = sorted({
        i for f in mesh.polygons if mesh.materials[f.material_index].name == "Sabrina_Face"
        for i in f.vertices
    })
    keys = mesh.shape_keys.key_blocks
    rest = np.array([keys["Basis"].data[i].co[:] for i in indices])
    smile = np.array([keys["SoftSmile"].data[i].co[:] for i in indices])
    height = rest @ up
    lift = (smile - rest) @ up
    for side in (-1, 1):
        across = side * rest[:, 1]
        strip = (rest @ front > 0.23) & (across > 0.08) & (across < 0.17)
        cheek = strip & (abs(height - 1.58) < 0.03)
        lower_lid = strip & (abs(height - 1.66) < 0.01)
        upper_lid = strip & (abs(height - 1.72) < 0.01)
        assert cheek.any() and lower_lid.any() and upper_lid.any(), "Missing smile samples"
        assert np.median(lift[cheek]) > 0.004, "Smile must raise the cheek"
        assert np.median(lift[lower_lid]) > np.median(lift[upper_lid]) + 0.002, (
            "Smile must narrow the eye from below"
        )


def check_lip_folds(mesh, up):
    """Catch the lip rim folding back into the cheek as the corners rise."""
    mesh.calc_loop_triangles()
    triangles = np.array([tuple(f.vertices) for f in mesh.loop_triangles
                          if mesh.materials[f.material_index].name == "Sabrina_Face"])
    keys = mesh.shape_keys.key_blocks
    rest = np.array([v.co[:] for v in keys["Basis"].data])
    # Test the lower face on the same diagonals at every weight. The upper
    # lids intentionally slide over the lower ones when blinking.
    triangles = triangles[(rest @ up)[triangles].mean(axis=1) < 1.62]
    ids, corners = np.unique(triangles, return_inverse=True)
    smile, jaw = (np.array([keys[name].data[i].co[:] for i in ids]) - rest[ids]
                  for name in ("SoftSmile", "Singing"))
    for lift, opening in ((0.5, 0), (0.9, 0), (1, 0), (1, 0.04), (0.95, 0.165), (0.07, 0.78), (0, 1)):
        pose = rest[ids] + lift * smile + opening * jaw
        # Merge the touching edges of the closed lips, like the UV splits.
        points, inverse = np.unique(pose.round(6), axis=0, return_inverse=True)
        faces = inverse.ravel()[corners].reshape(-1, 3).tolist()
        tree = BVHTree.FromPolygons(points, faces, all_triangles=True)
        for i, j in tree.overlap(tree):
            if i < j and set(faces[i]).isdisjoint(faces[j]):
                raise AssertionError(f"Lower face overlap at smile {lift}, jaw {opening}, triangles {i}, {j}")


def check_expressions(body):
    """Measure the lid and mouth shapes in the head's tilted rest frame."""
    mesh = body.data
    details = [f for f in mesh.polygons if mesh.materials[f.material_index].name == "Sabrina_Features"]
    features = sorted({i for f in details for i in f.vertices})
    assert features, "Missing eye and lip details"
    colors = mesh.color_attributes["Color"].data
    blue = {mesh.loops[loop].vertex_index for f in details for loop in f.loop_indices
            if colors[loop].color[2] > 0.2 and colors[loop].color[2] > 3 * colors[loop].color[0]}
    tilt = math.radians(35)
    up = np.array([math.cos(tilt), 0, math.sin(tilt)])
    front = Vector((math.sin(tilt), 0, -math.cos(tilt)))
    # Ear shells share the feature material and sit behind the eyeballs.
    ears = {i for i in features if mesh.vertices[i].co.dot(front) < 0.175}
    ear_points = np.array([mesh.vertices[i].co[:] for i in ears])
    assert len(ears) and (ear_points @ up).max() > 1.71, "Missing ear tips"
    left = ear_points[ear_points[:, 1] < 0] * [1, -1, 1]
    right = ear_points[ear_points[:, 1] > 0]
    assert len(left) == len(right) and np.allclose(
        np.sort(left, axis=0), np.sort(right, axis=0), atol=1e-5
    ), "Asymmetric ears"
    features = [i for i in features if i not in ears]
    height = {}
    for key in mesh.shape_keys.key_blocks:
        points = np.array([key.data[i].co[:] for i in features])
        height[key.name] = points @ up
    rest = height["Basis"]
    across = np.array([mesh.vertices[i].co.y for i in features])
    # Compare feature heights in head space, independent of the camera.
    for region in (rest > 1.6, rest < 1.6):
        left = region & (across < -0.001)
        right = region & (across > 0.001)
        for name, heights in height.items():
            error = np.abs(np.sort(heights[left]) - np.sort(heights[right]))
            assert error.max() < 0.002, f"{name} has uneven eye or lip heights"
    # Lashes ride the upper lids; the eyeballs behind them stay still.
    lash = (rest > 1.6) & (np.abs(height["Blink"] - rest) > 1e-6)
    for side in (-1, 1):
        lashes = lash & (across * side > 0)
        assert lashes.any() and (rest > 1.6)[~lash].any(), "Missing lashes or eyeballs"
        assert (height["Blink"] - rest)[lashes].mean() < -0.02, "Incomplete blink"
        assert (height["Wonder"] - rest)[lashes].mean() > 0.002, "Upper lid should rise"
        corner = (rest < 1.6) & (across * side > 0.035)
        assert (height["SoftSmile"] - rest)[corner].mean() > 0.008, "Mouth corner must lift"
    lips = (rest < 1.6) & (abs(across) < 0.01)
    assert np.ptp(height["Singing"][lips]) > np.ptp(rest[lips]) + 0.02, "Singing must part the lips"
    check_smile(mesh, up, np.array(front))
    check_lip_folds(mesh, up)
    features = np.array(features)
    check_eyes(mesh, features[(rest > 1.6) & ~lash], features[lash],
               np.array(sorted(blue & set(features[rest > 1.6].tolist()))), front)
    check_mouth(mesh, features[rest < 1.6], front)


def elbow_sections(rig, body):
    """Measure two radial widths of a thin rest-space ring at each elbow."""
    rest = np.array([(*v.co, 1.0) for v in body.data.vertices])
    front = Vector((math.sin(math.radians(35)), 0, -math.cos(math.radians(35))))
    sections = []
    for side in ("L", "R"):
        forearm = rig.pose.bones[f"Forearm_{side}"]
        support = rig.data.bones[f"Elbow_{side}"]
        assert support.parent == forearm.bone.parent
        assert np.allclose(support.matrix_local, forearm.bone.matrix_local, atol=0.00001)
        local = (np.array(forearm.bone.matrix_local.inverted()) @ rest.T).T[:, :3]
        # Bone-local Y runs along the forearm; X/Z span its cross-section.
        ring = (np.abs(local[:, 1]) < 0.012) & (np.linalg.norm(local[:, [0, 2]], axis=1) < 0.20)
        assert ring.sum() >= 16, f"{side}: insufficient elbow cross-section samples"
        hinge = forearm.bone.matrix_local.to_quaternion().inverted() @ (
            Vector((0, 1 if side == "L" else -1, 0)).cross(front)
        )
        axes = np.array((hinge.cross(Vector((0, 1, 0))), hinge)).T
        width = np.diff(np.quantile(local[ring] @ axes, (0.05, 0.95), axis=0), axis=0)[0]
        assert (width > 0.01).all()
        sections.append((forearm, ring, axes, width))
    return sections


def check_elbows(pose, sections, clip, frame):
    for forearm, ring, axes, width in sections:
        # Measure in the half-angle frame, not camera space: rotating a healthy
        # elbow must not look like thickness loss. Quantiles ignore outliers.
        posed_rest = forearm.parent.matrix @ forearm.parent.bone.matrix_local.inverted() @ forearm.bone.matrix_local
        half_rotation = Quaternion().slerp(forearm.rotation_quaternion, 0.5)
        elbow_frame = posed_rest @ half_rotation.to_matrix().to_4x4()
        points = np.column_stack((pose[ring], np.ones(ring.sum())))
        local = (np.array(elbow_frame.inverted()) @ points.T).T[:, :3]
        deformed = np.diff(np.quantile(local @ axes, (0.05, 0.95), axis=0), axis=0)[0]
        ratio = deformed / width
        assert ((ratio >= 0.95) & (ratio <= 1.05)).all(), (
            f"{clip}/{frame}/{forearm.name}: elbow thickness collapse/bulge {ratio}"
        )


def check_swimming_joints(rig, clip, start, end):
    """Check local motion so a rigid torso carried by the root cannot pass."""
    joints = ["Spine", "Chest", "Neck", "Head"]
    for side in ("L", "R"):
        joints.extend(f"{joint}_{side}" for joint in ("Clavicle", "UpperArm", "Forearm", "Hand"))
    rotations = {joint: [] for joint in joints}
    for frame in range(int(start), int(end) + 1):
        bpy.context.scene.frame_set(frame)
        if clip == "Dive":
            for side in ("L", "R"):
                upper = rig.pose.bones[f"UpperArm_{side}"]
                support = rig.pose.bones[f"Shoulder_{side}"]
                _, twist = upper.rotation_quaternion.to_swing_twist("Y")
                _, correction = support.rotation_quaternion.to_swing_twist("Y")
                if abs(twist) > math.radians(60):
                    assert 0.35 < -correction / twist < 0.60, f"Dive/{frame}: shoulder twist {side}"
        for joint in joints:
            rotations[joint].append(rig.pose.bones[joint].rotation_quaternion.normalized())
    for joint, samples in rotations.items():
        # q and -q represent the same pose.
        angles = [2 * math.acos(min(1, abs(q.dot(samples[0])))) for q in samples]
        assert max(angles) > math.radians(0.5), f"{clip}: locked {joint}"
        assert angles[-1] < math.radians(0.1), f"{clip}: loop seam at {joint}"


def main():
    rigs = [o for o in bpy.context.scene.objects if o.type == "ARMATURE"]
    assert len(rigs) == 1 and rigs[0].get("asset_id") == "sabrina"
    rig = rigs[0]
    for side in ("L", "R"):
        upper = rig.data.bones[f"UpperArm_{side}"]
        forearm = rig.data.bones[f"Forearm_{side}"]
        clavicle = rig.data.bones[f"Clavicle_{side}"]
        support = rig.data.bones[f"Shoulder_{side}"]
        assert support.parent == upper and forearm.parent == upper
        assert (support.head_local - upper.head_local).length < 0.00001
        assert 1.1 < upper.length / forearm.length < 1.3, "Elbow must separate anatomical arm lengths"
        assert clavicle.length < upper.length * 0.5, "Shoulder pivot must not sit halfway down the arm"
        assert (upper.tail_local - forearm.head_local).length < 0.00001
    meshes = [
        o for o in bpy.context.scene.objects
        if o.type == "MESH" and any(m.type == "ARMATURE" and m.object == rig for m in o.modifiers)
    ]
    assert len(meshes) == 2
    body = bpy.data.objects["Sabrina_Surface"]
    check_expressions(body)
    check_hair_roots(rig, body, bpy.data.objects["Sabrina_Groom"])
    check_jaw_seam(body)
    check_head_surface(body.data)
    sections = elbow_sections(rig, body)
    geometry = []
    for obj in meshes:
        rest = np.array([v.co[:] for v in obj.data.vertices])
        edges = np.array([e.vertices[:] for e in obj.data.edges])
        lengths = np.linalg.norm(rest[edges[:, 0]] - rest[edges[:, 1]], axis=1)
        measurable = lengths > 0.00001
        geometry.append((obj, edges[measurable], lengths[measurable]))
    previous_action = rig.animation_data.action
    previous_frame = bpy.context.scene.frame_current
    previous_subframe = bpy.context.scene.frame_subframe
    try:
        # The close pass enters and leaves on the first beat of the gameplay glide.
        rig.animation_data.action = bpy.data.actions["Swim"]
        bpy.context.scene.frame_set(0)
        glide = {b.name: b.rotation_quaternion.normalized() for b in rig.pose.bones}
        for name in CLIPS:
            rig.animation_data.action = bpy.data.actions[name]
            start, end = rig.animation_data.action.frame_range
            if name in ("Idle", "Swim", "Turn_Left", "Turn_Right", "Dive", "Greeting"):
                check_swimming_joints(rig, name, start, end)
            ratios = []
            hands = []
            for frame in range(int(start), int(end) + 1):
                bpy.context.scene.frame_set(int(frame), subframe=frame - int(frame))
                if name == "Greeting" and frame in (start, end):
                    for bone in rig.pose.bones:
                        alignment = abs(glide[bone.name].dot(bone.rotation_quaternion.normalized()))
                        assert alignment > 0.99999, f"Greeting/{frame}: glide mismatch at {bone.name}"
                hands.append([rig.pose.bones[f"Hand_{side}"].tail.copy() for side in ("L", "R")])
                if name in ("Idle", "Wave"):
                    palms = [
                        rig.pose.bones[f"Hand_{side}"].matrix.to_quaternion() @ Vector((1, 0, 0))
                        for side in ("L", "R")
                    ]
                    mirrored = Vector((palms[1].x, -palms[1].y, palms[1].z))
                    assert palms[0].dot(mirrored) > 0.95, f"{name}: reversed palm orientation"
                depsgraph = bpy.context.evaluated_depsgraph_get()
                for obj, edges, lengths in geometry:
                    evaluated = obj.evaluated_get(depsgraph)
                    pose = np.array([v.co[:] for v in evaluated.data.vertices])
                    assert np.isfinite(pose).all(), f"{name}: non-finite skin position"
                    if obj == body:
                        check_elbows(pose, sections, name, frame)
                    deformed = np.linalg.norm(pose[edges[:, 0]] - pose[edges[:, 1]], axis=1)
                    ratios.extend((deformed / lengths).tolist())
            lower, upper = np.quantile(ratios, (0.01, 0.99))
            assert max(ratios) < 2.0, f"{name}: abrupt skin-weight stretch ({max(ratios):.3f})"
            assert lower > 0.70 and upper < 1.35, f"{name}: widespread skin collapse/stretch"
            if name in ("Idle", "Swim", "Dive"):
                for side in range(2):
                    travel = max((a[side] - b[side]).length for a in hands for b in hands)
                    if name == "Idle":
                        assert travel > 0.15, f"{name}: static hand"
                    else:
                        assert 0.01 < travel < 0.4, f"{name}: moving arms should hold a quiet glide"
                    assert (hands[0][side] - hands[-1][side]).length < 0.01, f"{name}: loop seam"
                    if name == "Swim":
                        assert max(p[side].x for p in hands) < 0.2, "Swim hands must stay alongside the body"
                        assert min(abs(p[side].y) for p in hands) > 0.70, "Gliding hands must clear the hip fins"
                    if name == "Dive":
                        assert min(p[side].x for p in hands) > 1.5, "Dive hands must reach forward"
            if name == "Greeting":
                assert end - start == 180, "Credits need six seconds at 30 fps"
                assert hands[45][1].z > hands[0][1].z + 0.8, "Greeting must lift the right hand"
                span = [(left - right).length for left, right in hands]
                assert min(span[108], span[156]) > span[132] + 0.4, "Gather the arms for the spin"
            if name == "Throw":
                assert hands[33][1].x - hands[24][1].x > 0.7, "Throw must extend at 1.1s release"
            if name == "Wave":
                for side in range(2):
                    assert hands[8][side].x - hands[0][side].x > 0.7, "Wave needs a fast forward push"
            print(
                f"{name}: all frames finite; edge-length p01={lower:.3f}, "
                f"p99={upper:.3f}, maximum={max(ratios):.3f}; elbow thickness within 5%"
            )
    finally:
        rig.animation_data.action = previous_action
        bpy.context.scene.frame_set(previous_frame, subframe=previous_subframe)
    print("Sabrina Blender deformation checks passed")


if __name__ == "__main__":
    main()
