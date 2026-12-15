# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Generate the skinned scalp, swept locks, wisps and single woven braid.

Run in Blender on the maintained character after rebuilding its head.
Coordinates are in the Head rest frame (across, up, forward). The braid
has no action tracks. The game drives the connected joints at runtime.
"""
import math

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

TAU = 2 * math.pi
TILT = math.radians(35)
FRAME = np.array([[0, 1, 0], [math.cos(TILT), 0, math.sin(TILT)], [math.sin(TILT), 0, -math.cos(TILT)]])
LINKS = 10
BRAID_ROOT = 1.555
BRAID_LENGTH = 1.865
BRAID_VOLUME = 1.20
NAMES = ["Head"] + [f"Hair_0_{i + 1}" for i in range(LINKS)]


def unit(v):
    return v / np.maximum(1e-10, np.linalg.norm(v, axis=-1, keepdims=True))


def smooth(a, b, x):
    s = np.clip((x - a) / (b - a), 0, 1)
    return s * s * (3 - 2 * s)


def axis(t):
    return np.array([0.035 + 0.134 * t, BRAID_ROOT - BRAID_LENGTH * t,
                     -0.296 - 0.166 * t - 0.079 * np.sin(math.pi * t)])


def spine(rig):
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    bones = rig.data.edit_bones
    for bone in list(bones):
        if bone.name.startswith("Hair_"):
            bones.remove(bone)
    for i in range(LINKS):
        bone = bones.new(NAMES[i + 1])
        bone.head = axis(i / LINKS) @ FRAME
        bone.tail = axis((i + 1) / LINKS) @ FRAME
        bone.parent = bones[NAMES[i]]
        bone.use_connect = i > 0
        bone.align_roll(Vector((0, 1, 0)))
    bpy.ops.object.mode_set(mode="OBJECT")
    rig["hair_chains"], rig["hair_segments"] = 1, LINKS


def clean_fringe(body):
    """Retire the remnants of the imported hair from the skin material."""
    mesh = body.data
    built = mesh.attributes["head_build"].data
    old = [p.index for p in mesh.polygons
           if mesh.materials[p.material_index].name == "Sabrina_Face" and not built[p.index].value]
    if old:
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[bm.faces[i] for i in old], context="FACES")
        bm.to_mesh(mesh)
        bm.free()
        mesh.update()


def image(name, rgb, alpha=None, normal=False):
    height, width = rgb.shape[:2]
    img = bpy.data.images.get(name) or bpy.data.images.new(name, width, height, alpha=alpha is not None)
    img.colorspace_settings.name = "Non-Color" if normal else "sRGB"
    img.file_format = "PNG"
    img.filepath_raw = "//" + name + ".png"
    rgba = np.ones((height, width, 4), dtype=np.float32)
    rgba[:, :, :3] = np.clip(rgb, 0, 1)
    if alpha is not None:
        rgba[:, :, 3] = alpha
    img.pixels.foreach_set(rgba.ravel())
    img.update()
    img.pack()
    return img


def textures():
    """Lay the fibres along U so exported tangents follow the locks."""
    rng = np.random.default_rng(413)
    v, u = np.mgrid[0:1:2048j, 0:1:2048j].astype(np.float32)
    wave = v + 0.0024 * np.sin(7 * u + 18 * v) + 0.0007 * np.cos(14 * u + 56 * v)
    comb = np.zeros_like(u)
    for n, weight in [(33, 0.061), (131, 0.057), (483, 0.058), (1403, 0.088)]:
        noise = rng.normal(0, weight * 0.92, n)
        comb += np.interp(wave + 0.00045 * np.sin(12 * u + n * v), np.linspace(0, 1, n), noise)
    comb += 0.037 * np.sin(14 * u + 66 * v + np.sin(v * 140)) + 0.024 * np.cos(u * 30 + 1103 * v)
    tint = np.array([0.852, 0.636, 0.448], dtype=np.float32)
    color = tint + comb[..., None] * np.array([0.86, 1.05, 1.24], dtype=np.float32)
    # Darker honey at the roots and soft, pale tips. Preserve the
    # directional fibre pattern across the entire length of each lock.
    color *= (0.87 + 0.13 * smooth(0.0, 0.22, u) + 0.035 * smooth(0.60, 0.97, u))[..., None]
    # Reserve swatches at the top of the atlas for the midnight headband, gold, pearl and sea glass.
    color[v > 0.919] = [0.038, 0.082, 0.137]
    color[v > 0.94] = [0.96, 0.665, 0.278]
    color[v > 0.96] = [1.0, 0.929, 0.774]
    color[v > 0.98] = [0.119, 0.756, 0.739]
    albedo = image("Sabrina_Braid", color)
    slope = np.clip(2.4 * np.gradient(comb[::2, ::2], axis=0), -0.39, 0.39)
    slope[940:] = 0
    normal = np.stack([np.zeros_like(slope), -slope, np.ones_like(slope)], axis=2)
    normal_map = image("Sabrina_Fibres", 0.5 + 0.5 * unit(normal), normal=True)

    # Four unequal hairs per card, with tapered tips and no dark border.
    v, u = np.mgrid[0:1:512j, 0:1:512j].astype(np.float32)
    alpha = np.zeros_like(u)
    for i, t in enumerate((0.09, 0.31, 0.48, 0.84)):
        strand = t + 0.028 * np.sin(4 * u + i) + 0.022 * np.cos(7 * u + 2.3 * i)
        width = (0.021, 0.040, 0.034, 0.017)[i] * smooth(0, 0.085, u) * smooth(1.0, 0.56, u)
        alpha = np.maximum(alpha, smooth(width + 0.009, width - 0.008, np.abs(v - strand)))
    strands = tint + (0.086 * np.sin(41 * v + 3 * u))[..., None]
    return albedo, normal_map, image("Sabrina_Flyaways", strands, alpha)


def material(name, albedo, normal=None):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    connect = mat.node_tree.links.new
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    shader = nodes.new("ShaderNodeBsdfPrincipled")
    shader.location = (-290, 0)
    shader.inputs["Roughness"].default_value = 0.44
    shader.inputs["Metallic"].default_value = 0
    connect(shader.outputs[0], out.inputs[0])
    tex = nodes.new("ShaderNodeTexImage")
    tex.location = (-1050, 250)
    tex.image = albedo
    rgb = nodes.new("ShaderNodeVertexColor")
    rgb.layer_name = "Color"
    rgb.location = (-1020, -40)
    multiply = nodes.new("ShaderNodeMixRGB")
    multiply.blend_type = "MULTIPLY"
    multiply.inputs[0].default_value = 1
    multiply.location = (-610, 160)
    connect(tex.outputs["Color"], multiply.inputs[1])
    connect(rgb.outputs["Color"], multiply.inputs[2])
    connect(multiply.outputs[0], shader.inputs["Base Color"])
    mat.use_backface_culling = normal is not None
    if normal:
        n = nodes.new("ShaderNodeTexImage")
        n.location = (-1020, -320)
        n.image = normal
        bump = nodes.new("ShaderNodeNormalMap")
        bump.location = (-610, -180)
        connect(n.outputs[0], bump.inputs["Color"])
        connect(bump.outputs[0], shader.inputs["Normal"])
    else:
        mask = nodes.new("ShaderNodeMath")
        mask.operation = "GREATER_THAN"
        mask.location = (-600, -155)
        mask.inputs[1].default_value = 0.42
        connect(tex.outputs["Alpha"], mask.inputs[0])
        connect(mask.outputs[0], shader.inputs["Alpha"])
    return mat


def spline(controls, count):
    """Catmull-Rom through the parting, brow, temple and nape landmarks."""
    pts = np.array(controls, dtype=float)
    a = np.linspace(0, len(pts) - 1, count, endpoint=True)
    i = np.minimum(a.astype(int), len(pts) - 2)
    s = (a - i)[:, None]
    pad = np.vstack((2 * pts[0] - pts[1], pts, 2 * pts[-1] - pts[-2]))
    p, q, r, t = (pad[i + j] for j in range(4))
    return q + 0.5 * s * ((r - p) + s * ((2 * p - 5 * q + 4 * r - t) + s * (3 * (q - r) - p + t)))


class Hair:
    def __init__(self):
        self.vertices, self.faces, self.uv = [], [], []
        self.colors, self.parts, self.free = [], [], []
        self.rng = np.random.default_rng(564)

    def ring(self, xyz, shade, free):
        idx = np.arange(len(xyz)) + len(self.vertices)
        self.vertices.extend(xyz)
        self.colors.extend(np.broadcast_to(np.asarray(shade)[:, None], (len(xyz), 3)))
        self.free.extend([free] * len(xyz))
        return idx

    def join(self, a, b, u0, u1, v, card=False):
        for j in range(len(v) - 1):
            k = (j + 1) % len(a)
            self.faces.append((a[j], a[k], b[k], b[j]))
            self.parts.append(int(card))
            self.uv.extend([(u0, v[j]), (u0, v[j + 1]), (u1, v[j + 1]), (u1, v[j])])

    def tube(self, xyz, radii, sides, *, depth=0.8, shade=1.0, free=False,
             outside=None, band=None, card=False):
        # Parallel transport avoids the twisting seam of a Frenet frame at a curl's inflection.
        tangents = unit(np.gradient(xyz, axis=0))
        length = np.r_[0, np.cumsum(np.linalg.norm(np.diff(xyz, axis=0), axis=1))]
        u = 0.005 + 0.99 * length / length[-1]
        radius = np.broadcast_to(radii, len(xyz))
        brightness = np.broadcast_to(shade, len(xyz))
        guide = np.array([0., 0., 1.])
        start = self.rng.uniform(0.01, 0.49)
        angles = np.arange(sides) * TAU / sides
        v = np.linspace(start, start + np.clip(np.median(radius) * 7, 0.09, 0.42), sides + 1)
        if band:
            v = np.linspace(band - 0.007, band + 0.007, sides + 1)
        if card:
            v = np.array([0.005, 0.995])
        for i, (pt, t, r) in enumerate(zip(xyz, tangents, radius)):
            if outside is not None:
                guide = unit(pt - [0, 1.745, 0.065]) if outside == "scalp" else np.array(outside)
            normal = unit(guide - t * (guide @ t))
            across = np.cross(normal, t)
            guide = normal
            if card:
                offset = np.array([-across, across]) * r
                color = np.full(2, brightness[i])
            else:
                edge = np.sin(angles)
                swell = 1.0 if band else 1 + 0.035 * np.sin(3 * angles + 5 * u[i])
                offset = (
                    np.outer(np.cos(angles), across) + np.outer(edge, normal) * depth
                ) * np.asarray(swell).reshape(-1, 1) * r
                color = brightness[i] * (1 if band else 0.83 + 0.17 * edge) * np.ones(sides)
            ring = self.ring(pt + offset, color, free)
            if i:
                self.join(previous, ring, u[i - 1], u[i], v, card)
            previous = ring
            # Close both ends with tiny bevels. A root can show at the part
            # even if its centre sits beneath the adjacent sweep.
            if not card and i in (0, len(xyz) - 1):
                sign = 1 if i else -1
                tip = self.ring([pt + sign * 0.29 * r * t], [brightness[i]], free)[0]
                for j, current in enumerate(ring):
                    k = (j + 1) % sides
                    self.faces.append((current, ring[k], tip) if i else (ring[k], current, tip))
                    self.parts.append(0)
                    self.uv.extend([(u[i], v[j if i else j + 1]), (u[i], v[j + 1 if i else j]),
                                    (u[i] + sign * 0.004, (v[j] + v[j + 1]) * 0.5)])

    def lock(self, path, side, count, sides, **kw):
        pts = spline(path, count) / 1000
        pts[:, 0] *= side
        self.tube(pts[:, :3], np.maximum(0.0003, pts[:, 3]), sides, **kw)

    def write(self, obj, materials):
        mesh = bpy.data.meshes.new("Sabrina_Braid")
        xyz = np.asarray(self.vertices)
        mesh.from_pydata((xyz @ FRAME).tolist(), [], self.faces)
        mesh.update()
        for mat in materials:
            mesh.materials.append(mat)
        mesh.polygons.foreach_set("material_index", np.asarray(self.parts, dtype=np.int32))
        mesh.polygons.foreach_set("use_smooth", np.ones(len(self.faces), dtype=bool))
        mesh.uv_layers.new(name="UVMap").data.foreach_set("uv", np.asarray(self.uv, dtype=np.float32).ravel())
        loops = np.empty(len(mesh.loops), dtype=np.int32)
        mesh.loops.foreach_get("vertex_index", loops)
        rgba = np.c_[self.colors, np.ones(len(xyz))]
        mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER").data.foreach_set(
            "color", rgba[loops].astype(np.float32).ravel())
        old = obj.data
        obj.vertex_groups.clear()
        obj.data = mesh
        if not old.users:
            bpy.data.meshes.remove(old)
        groups = [obj.vertex_groups.new(name=n) for n in NAMES]
        # Share the root with Head over a broad band. Fibres at the same
        # height in all three plaits receive the same pair of joint weights.
        position = (BRAID_ROOT - xyz[:, 1]) / BRAID_LENGTH * LINKS
        weights = np.clip(1 - np.abs(position[:, None] - np.arange(LINKS + 1)), 0, 1)
        weights[:, 0] = np.maximum(weights[:, 0], (position <= 0) | ~np.array(self.free))
        weights[~np.array(self.free), 1:] = 0
        weights[(position >= LINKS) & np.array(self.free), -1] = 1
        for group, values in zip(groups, weights.T):
            for i in np.flatnonzero(values > 1e-6):
                group.add([int(i)], float(values[i]), "REPLACE")
        mesh.update()
        print("Groom triangles", sum(len(f) - 2 for f in self.faces), "including", 2 * sum(self.parts), "card triangles")


def crown(hair):
    """Foundation inside the locks. Turn the hairline back into the forehead and nape."""
    n = 36
    a = -np.arange(n) * TAU / n
    angle = np.arccos(np.cos(a))
    limit = np.interp(angle, [0, 0.23, 0.49, 0.72, 1., 1.24, 1.48, 1.77, 2.26, 2.7, math.pi],
                      [1.055, 1.010, 1.085, 1.294, 1.49, 1.72, 1.82, 2.06, 2.31, 2.44, 2.49])
    steps = np.r_[np.linspace(0.001, 0.94, 9), 0.98, 1]
    for i, t in enumerate(steps):
        theta = limit * t
        r = 1 - 0.215 * smooth(0.935, 1, t)
        x = 0.255 * r * np.sin(theta) * np.sin(a)
        y = 1.745 + 0.304 * r * np.cos(theta)
        z = 0.062 + 0.340 * r * np.sin(theta) * np.cos(a)
        ring = hair.ring(np.stack((x, y, z), axis=1), np.full(n, 0.59 - 0.19 * t**4), False)
        if i:
            hair.join(previous, ring, steps[i - 1] * 0.96, t * 0.96, np.linspace(0.012, 0.91, n + 1))
        previous = ring


def gathered(hair):
    # Guides in thousandths of a model unit. Each fourth coordinate is the
    # half-width of a lock. Overlapping sweeps meet at the off-centre knot.
    paths = [
        [(0, 2036, 54, 23), (95, 2028, 30, 58), (160, 1990, -24, 67), (178, 1902, -136, 73),
         (141, 1772, -240, 69), (90, 1646, -258, 59), (26, 1535, -227, 22)],
        [(0, 2033, 129, 23), (108, 2021, 119, 63), (189, 1977, 67, 66), (236, 1874, -27, 64),
         (215, 1765, -150, 69), (142, 1650, -233, 67), (40, 1540, -252, 33)],
        [(0, 2005, 210, 22), (108, 2007, 204, 62), (198, 1950, 142, 72), (250, 1839, 67, 71),
         (237, 1724, -67, 58), (163, 1620, -208, 63), (36, 1544, -246, 40)],
        [(0, 1967, 277, 19), (96, 1985, 274, 56), (195, 1939, 233, 70), (252, 1853, 172, 67),
         (264, 1762, 81, 62), (223, 1663, -52, 65), (143, 1585, -182, 54), (35, 1538, -244, 27)],
        [(0, 1925, 312, 18), (85, 1955, 337, 52), (177, 1915, 316, 68), (243, 1839, 258, 65),
         (282, 1757, 149, 58), (248, 1687, 15, 51), (160, 1567, -155, 58), (29, 1539, -247, 33)],
        [(0, 1896, 325, 10), (59, 1916, 377, 33), (134, 1883, 389, 62), (194, 1828, 352, 58),
         (256, 1770, 251, 54), (287, 1745, 140, 43), (261, 1697, 25, 34), (193, 1613, -80, 20)],
        [(222, 1738, 100, 26), (231, 1676, 37, 48), (222, 1617, -26, 52), (154, 1541, -133, 62),
         (75, 1518, -198, 62), (18, 1542, -220, 38)],
    ]
    for side in (-1, 1):
        for j, path in enumerate(paths):
            q = np.array(path, float)
            q[:, 0] += 35 * side * smooth(1730, 1530, q[:, 1])
            q[:, 1] += side * 4 * np.sin(q[:, 0] * 0.026)
            q[0, 0] -= 15 + side * (9 + 12 * math.sin(1.7 * j))
            # Sweep one side over the off-centre part and blend at the roots.
            q[:2, 1] += side * 4
            q[:2, 3] *= 1 + 0.21 * side
            q[1:, 1] -= 6 * smooth(0, 115, q[1:, 0]) * smooth(1, 2, j)
            if j == 6:
                q[1:5, 0] -= 14
                q[1:5, 2] -= 13
                q[:, 3] *= 0.95
            q[0, :3] -= unit(q[0, :3] - [0, 1745, 65]) * 12
            q[0, 3] *= 0.55
            tone = (0.87 + 0.15 * math.sin(1.43 * j)) * (0.70 + 0.30 * smooth(0, 0.23, np.linspace(0, 1, 17)))
            hair.lock(q, side, 17, 8, depth=0.58, shade=tone, outside="scalp")
        # Narrow raised ridges interrupt the large sweeps of the crown.
        for j in (3, 5):
            q = np.array(paths[j], float)
            q[:2, 1] += side * 4
            q[:, :3] += unit(q[:, :3] - [0, 1745, 65]) * q[:, 3:] * 0.51
            q[0, :3] -= unit(q[0, :3] - [0, 1745, 65]) * 30
            q[:, 3] *= 0.29
            q[:, 0] += 35 * side * smooth(1730, 1530, q[:, 1])
            hair.lock(q, side, 14, 5, depth=0.55, shade=1.04, outside="scalp")


def low_sweep(hair):
    """Sweep the side hair around the ear and into the nape, behind the free curls."""
    for side in (-1, 1):
        guide = np.array([
            (192, 1831, 200, 21), (251, 1774, 161, 41), (267, 1716, 70, 39),
            (253, 1676, -6, 43), (242, 1621, -64, 54), (210, 1563, -120, 55),
            (169, 1532, -176, 52), (98, 1524, -221, 47), (33, 1550, -238, 24),
        ], float)
        guide[:, 0] += 35 * side * smooth(0, -221, guide[:, 2])
        guide[:, 1] += side * 8 * np.sin(np.linspace(0, math.pi, len(guide)))
        hair.lock(guide, side, 24, 8, depth=0.73, shade=0.85, outside="scalp")
        edge = guide.copy()
        edge[:, 0] += [0, 9, 20, 13, 20, 18, 12, 0, 0]
        edge[:, 1] -= [0, 0, 1, 12, 27, 35, 29, 21, 4]
        edge[:, 2] += [0, 17, 16, 6, 8, 9, 0, 0, 0]
        edge[:, 3] *= 0.48
        hair.lock(edge, side, 19, 6, depth=0.75, shade=0.99, outside="scalp")
        # A separate, finer curl rolls just below the earlobe and tucks
        # back under the weave. It should not end in a straight cut.
        under = np.array([
            (212, 1712, 145, 15), (233, 1658, 124, 26), (244, 1595, 76, 33),
            (253, 1552, 20, 32), (239, 1517, -47, 29), (197, 1495, -127, 27),
            (142, 1496, -193, 24), (83, 1510, -233, 21), (29, 1547, -235, 8),
        ], float)
        under[:, 0] += 35 * side * smooth(0, -221, under[:, 2])
        under[:, 1] -= side * 9 * np.sin(np.linspace(0, math.pi, len(under)))
        hair.lock(under, side, 25, 7, depth=0.75, shade=0.90, outside="scalp")
        under[:, 1] -= 18
        under[:, 3] *= 0.57
        hair.lock(under, side, 16, 2, card=True, shade=1.07, outside="scalp")


def framing(hair):
    """Soft parted fringe and loose tapered curls near the pointed ears."""
    for side in (-1, 1):
        # Break up the visible centre seam of the cap in front of the band.
        part = np.array([
            (-16, 1913, 300, 11), (8, 1949, 315, 30), (52, 1966, 309, 37),
            (129, 1954, 290, 40), (202, 1896, 278, 25), (245, 1826, 209, 12),
        ], float)
        part[:3, 0] -= side * 10
        part[:, 1] += side * 6
        hair.lock(part, side, 19, 7, depth=0.64, shade=0.91, outside="scalp")
        bang = np.array([(-12, 1911, 317, 15), (35, 1927, 360, 29), (71, 1897, 388, 34),
                         (101, 1846, 397, 37), (145, 1806, 382, 32), (195, 1782, 339, 28),
                         (245, 1761, 275, 26), (265, 1755, 203, 24), (267, 1749, 134, 17),
                         (264, 1706, 73, 4)], float)
        bang[:, 1] += (side * 9) * np.sin(np.linspace(0, math.pi, len(bang)))
        # Open the sweep above one brow. The tips tuck behind the
        # temple so the side lock can travel back towards the braid.
        bang[:4, 0] -= side * 10
        bang[:, 0] += [0, 3, 10, 12, 14, 14, 11, 6, 0, 0]
        bang[:, 1] += np.array([0, 1, 3, 7, 9, 13, 9, 2, 0, 0])
        hair.lock(bang, side, 29, 9, depth=0.68, shade=0.61 + 0.42 * smooth(0.0, 0.24, np.linspace(0, 1, 29)), outside="scalp")
        brow = bang.copy()
        brow[:, 1] -= [0, 9, 11, 15, 15, 13, 12, 10, 7, 0]
        brow[:, 0] -= [0, 8, 10, 8, 0, 0, 0, 0, 0, 0]
        brow[:, 2] += [1, 6, 9, 14, 14, 13, 8, 4, 0, 0]
        brow[:, 3] *= 0.235
        hair.lock(brow, side, 23, 6, depth=0.61, shade=1.09, outside="scalp")
        curl = np.array([(198, 1811, 220, 12), (224, 1740, 220, 24), (208, 1675, 220, 26),
                         (191, 1607, 197, 23), (194, 1531, 148, 19), (225, 1457, 100, 18),
                         (259, 1395, 102, 14), (268, 1349, 145, 10), (255, 1316, 190, 5),
                         (227, 1292, 226, 0.7)], float)
        t = np.linspace(0, 1, len(curl))
        curl[:, 0] += 17 * side * t * np.sin(t * 5)
        curl[:, 1] += 32 * side * t**2
        curl[:, 2] += 43 * side * t**2
        curl[:, 0] += [0, 2, 6, 13, 16, 21, 17, 9, 0, 0]
        # Frame the cheek without covering its outer contour in profile.
        curl[:, 0] += [0, 4, 12, 26, 34, 30, 20, 15, 11, 6]
        curl[:, 2] -= [0, 0, 18, 34, 41, 46, 49, 39, 27, 19]
        curl[:, 3] *= 1.10
        hair.lock(curl, side, 27, 7, depth=0.82, shade=0.95)
        tucked = [(219, 1790, 150, 20), (238, 1706, 181, 31), (216, 1635, 178, 26), (213, 1559, 135, 23),
                  (244, 1496, 99, 20), (282, 1447, 111, 16), (294, 1406, 159, 12), (270, 1368, 202, 7),
                  (242, 1354, 217, 0.5)]
        tucked = np.array(tucked, float)
        tucked[3:, 1] += (8 - 29 * side) * np.linspace(0, 1, 6)
        tucked[:, 0] += [0, 3, 9, 18, 22, 17, 13, 11, 6]
        tucked[:, 0] += [0, 2, 14, 25, 30, 27, 21, 14, 8]
        tucked[:, 2] -= [0, 0, 32, 54, 72, 81, 65, 50, 37]
        tucked[:, 3] *= 1.18
        tucked[:, 2] -= 16 * np.sin(np.linspace(0, math.pi, len(tucked)))
        hair.lock(tucked, side, 25, 7, shade=0.82)
        loose = [(161, 1795, 278, 12), (207, 1744, 263, 18), (221, 1681, 247, 16),
                 (201, 1618, 240, 15), (175, 1559, 222, 10), (162, 1509, 180, 7), (184, 1460, 158, 0.3)]
        loose = np.array(loose, float)
        loose[:, 0] += [0, 4, 7, 18, 33, 42, 49]
        loose[:, 2] -= [0, 0, 8, 24, 31, 56, 90]
        hair.lock(loose, side, 21, 6, shade=1.05)
        # A fine wisp sweeps from the fringe behind the ear, leaving
        # daylight between the curl and the heavier gathered section.
        drift = np.array([
            (132, 1813, 367, 3), (201, 1786, 339, 5), (261, 1760, 283, 8),
            (280, 1720, 178, 8), (284, 1679, 55, 6), (263, 1640, -60, 3),
            (233, 1646, -142, 1),
        ], float)
        drift[:, 1] += side * 11 * np.sin(np.linspace(0, math.pi, len(drift)))
        hair.lock(drift, side, 24, 5, shade=1.07, depth=0.63)
        drift[:, 1] -= [0, 12, 17, 16, 20, 12, 0]
        drift[:, 3] *= 1.48
        hair.lock(drift, side, 22, 2, shade=1.05, card=True, outside="scalp")
        for path, direction, width in [(brow, -1, 8), (bang, 1, 7), (curl, -1, 11), (curl, 1, 12),
                                        (tucked, 1, 9), (loose, -1, 8)]:
            q = np.array(path, float)
            f = np.sin(np.linspace(0, math.pi, len(q)))
            if path is bang or path is brow:
                q[:, 1] += direction * (q[:, 3] + width * 0.75) * f
                q[:, 2] += 5 * f
            else:
                q[:, 0] += direction * (q[:, 3] + width) * f
                q[:, 2] += 9 * f
            q[:, 3] = width * (0.55 + f)
            hair.lock(q, side, 17, 2, shade=0.94, card=True, outside="scalp")
        # Short fine hairs break up the part and the temple edge.
        for j in range(3):
            q = np.array([(1, 1916, 342, 4), (22, 1893, 352, 10), (45, 1878, 365, 12),
                          (67, 1844, 359, 9), (100, 1819, 342, 4)], float)
            q[:, 0] += 9 * j
            q[:, 1] += j * 3 - 3
            q[:, 2] += 6 * j
            hair.lock(q, side, 10, 2, shade=0.73, card=True, outside="scalp")
        for j in range(2):
            strand = bang.copy()
            strand[:, 0] -= j * 5 + 3
            strand[:, 1] -= 12 + j * 6
            strand[:, 2] += 20 + j * 3
            strand[:, 3] = 9 + j * 2
            hair.lock(strand, side, 20, 2, card=True, shade=0.81 + 0.09 * j, outside="scalp")


def headband(hair):
    """Fit the narrow band from the portrait to the outermost swept locks."""
    mesh = BVHTree.FromPolygons([tuple(p) for p in hair.vertices],
                                 [f for f, part in zip(hair.faces, hair.parts) if not part])
    base = np.array([0, 1.745, 0.065])
    a = np.linspace(-1.58, 1.58, 39)
    rays = unit(np.stack((np.sin(a), np.cos(a), 0.44 * np.cos(a) + 0.11), axis=1))
    radii = np.array([0.6 - mesh.ray_cast(base + 0.6 * d, -d)[3] for d in rays])
    # Fit a continuous arch over the grooves between individual locks.
    # Average the left and right silhouette, then fair the curvature.
    radius = np.maximum(radii, radii[::-1])
    for _ in range(90):
        radius[1:-1] = 0.5 * radius[1:-1] + 0.25 * (radius[:-2] + radius[2:])
        radius[0] = radius[-1] = radius[1]
    ends = smooth(1.09, 1.58, np.abs(a))
    path = base + rays * (radius + 0.005 - 0.069 * ends)[:, None]
    # The band rests on the crown. Ease the high points into its curve and
    # lift the part slightly beneath it so the silhouette stays connected.
    xyz = np.asarray(hair.vertices) - base
    angles = np.arctan2(xyz[:, 0], xyz[:, 1])
    section = np.stack([np.interp(angles, a, coord) for coord in path.T], axis=1) - base
    normal = unit(section)
    delta = xyz - section
    height = (normal * delta).sum(axis=1)
    gap = np.linalg.norm(delta - normal * height[:, None], axis=1)
    press = smooth(0.074, 0.022, gap) * smooth(1.34, 0.99, np.abs(angles))
    press *= smooth(-0.081, -0.024, height)
    xyz -= normal * (press * (0.88 * height + 0.003))[:, None]
    hair.vertices = list(xyz + base)
    hair.tube(path, 0.025 - 0.011 * ends, 8, depth=0.445, outside="scalp", band=0.93)


def plait(hair):
    # Three phase-offset figure eights pass over and under one another.
    t = np.linspace(0, 0.821, 91)
    size = BRAID_VOLUME * (1.0 - 0.375 * t - 0.168 * smooth(0.718, 0.821, t))
    size *= 1 + 0.033 * np.sin(21 * t + 0.9)
    for i in range(3):
        phase = TAU * (3.69 * t + 0.044 * np.sin(8 * t) + i / 3)
        curve = axis(t).T
        curve[:, 0] += size * 0.069 * np.sin(phase) + 0.013 * np.sin(13 * t)
        curve[:, 2] += size * 0.040 * np.sin(2 * phase)
        radius = size * 0.052 * (1 + 0.042 * np.cos(phase * 3 + i)) * smooth(-0.026, 0.018, t)
        hair.tube(curve, radius, 8, depth=0.88, shade=1 - 0.075 * i, free=True)
        for side in [-1, 1]:
            detail = curve.copy()
            detail[:, 2] += side * radius * 0.82
            detail[:, 0] += 0.011 * np.cos(phase + side)
            hair.tube(detail[::2], radius[::2] * 0.31, 2, free=True, card=True, shade=1.06, outside=[0, 0, side])
    tie = axis(0.814)
    for y, rad, band in [(0, 0.059, 0.99), (-0.021, 0.057, 0.95), (0.021, 0.062, 0.95)]:
        offsets = np.linspace(-1, 1, 4)
        centers = tie + np.outer(offsets, [0.0, 0.014, 0]) + [0, y, 0]
        hair.tube(centers, rad * BRAID_VOLUME * (1 - 0.12 * offsets**2), 12, depth=0.93, free=True, band=band)
    for j in range(6):
        a = TAU * j / 6
        f = np.linspace(0, 1, 11)
        tail = axis(0.816 + f * (0.182 + 0.016 * math.sin(4 * a))).T
        tail[:, 0] += (0.023 + 0.024 * np.sin(math.pi * f)) * np.sin(a + 0.8 * f) + 0.032 * f**2
        tail[:, 2] += (0.020 + 0.017 * np.sin(math.pi * f)) * np.cos(a + 0.8 * f) + 0.047 * np.sin(f * 4)
        locks = BRAID_VOLUME * (0.02 + 0.011 * np.sin(math.pi * f) - 0.0195 * f**2)
        hair.tube(tail, locks, 6, free=True, shade=0.93 + 0.11 * math.sin(a))
    # A small pearl sits against the turquoise wrap.
    v = np.linspace(-1.50, 1.50, 7)
    pearl = tie + np.stack((v * 0, 0.034 * np.sin(v), v * 0 - 0.066), axis=1)
    hair.tube(pearl, 0.034 * np.cos(v), 10, depth=1, shade=1.1, band=0.97, free=True)


def main():
    body = bpy.data.objects["Sabrina_Surface"]
    groom = bpy.data.objects["Sabrina_Groom"]
    rig = body.find_armature()
    if not bpy.data.filepath or rig.get("asset_id") != "sabrina":
        raise RuntimeError("Open the maintained Sabrina source to create the braid")
    clean_fringe(body)
    spine(rig)
    hair = Hair()
    crown(hair)
    gathered(hair)
    low_sweep(hair)
    framing(hair)
    # Round the crown over the part.
    xyz = np.asarray(hair.vertices)
    x, y, z = xyz.T
    crest = smooth(1.907, 2.035, y)
    y += crest * (0.027 * np.exp(-(x / 0.060)**2) - 0.007 * np.exp(-((abs(x) - 0.098) / 0.062)**2))
    hair.vertices = list(xyz)
    headband(hair)
    # Adapt the cap and face-framing strands together. The ten braid
    # pivots below the nape are defined independently of the face scale.
    pivot = np.array(body["portrait_pivot"])
    hair.vertices = list(pivot + (np.array(hair.vertices) - pivot) * body["portrait_scale"])
    plait(hair)
    albedo, normal, alpha = textures()
    hair.write(groom, [material("Sabrina_Hair", albedo, normal), material("Sabrina_Wisps", alpha)])
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)


if __name__ == "__main__":
    main()
