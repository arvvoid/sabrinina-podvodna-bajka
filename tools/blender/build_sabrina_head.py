# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Rebuild Sabrina's head in the maintained source: skull, lids, lips, eyes and face paint.

blender --background art/characters/sabrina.blend --python-exit-code 1 \
    --python tools/blender/build_sabrina_head.py

The head is one closed skin with edge loops around the eye openings and the
mouth, eyeballs behind the lids, lashes and a mouth interior. The body neck loop and the
separately skinned braid and hairline are preserved.
Running it again replaces the head it built before, including hand edits to it.

Measurements use the Head bone's rest frame: x across, y up the bone and z out
of the face.
"""

import math
from pathlib import Path

import bmesh
import bpy
import numpy as np

TILT = math.radians(35)
# Rows are the head axes (across, up, front) in model space.
FRAME = np.array([
    [0.0, 1.0, 0.0],
    [math.cos(TILT), 0.0, math.sin(TILT)],
    [math.sin(TILT), 0.0, -math.cos(TILT)],
])
EXPRESSIONS = ("Blink", "SoftSmile", "Singing", "Wonder")
OWNED = "head_build"  # Face attribute marking the polygons this script may replace.

EYE = np.array([0.096, 1.688, 0.236])  # Right eyeball centre; mirrored for the left.
EYE_RADIUS = 0.076
LID = 0.006
EYE_OPENING = np.array([0.099, 1.683])
EYE_WIDTH = 0.0945
IRIS = 0.0246
GAZE = np.array([-0.008, 0.059, 1.0])  # Right eye; the left mirrors it.
MOUTH = 1.503
MOUTH_HALF_WIDTH = 0.0605
CENTER = np.array([0.0, 1.74, 0.03])  # Rays from here reach every part of the skin once.
NECK_AXIS = 0.028
PORTRAIT_SCALE = 1.17  # Around the upper neck, shared with the fitted groom.
PORTRAIT_PIVOT = (0.0, 1.50, 0.086)


def to_head(points):
    return np.asarray(points) @ FRAME.T


def to_model(points):
    return np.asarray(points) @ FRAME


def mirrored(points):
    return points * np.array([-1.0, 1.0, 1.0])


def smoothstep(a, b, x):
    t = np.clip((np.asarray(x, dtype=float) - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# Form: signed distance to the skin, blended from simple volumes.

def sphere(p, center, radius):
    return np.linalg.norm(p - np.asarray(center), axis=1) - radius


def ellipsoid(p, center, radii):
    radii = np.asarray(radii)
    q = (p - np.asarray(center)) / radii
    length = np.linalg.norm(q, axis=1)
    return length * (length - 1) / np.maximum(np.linalg.norm(q / radii, axis=1), 1e-9)


def capsule(p, start, end, start_radius, end_radius=None):
    start, end = np.asarray(start, dtype=float), np.asarray(end, dtype=float)
    end_radius = start_radius if end_radius is None else end_radius
    offset, axis = p - start, end - start
    along = np.clip(offset @ axis / (axis @ axis), 0, 1)
    radius = start_radius + (end_radius - start_radius) * along
    return np.linalg.norm(offset - along[:, None] * axis, axis=1) - radius


def join(a, b, blend):
    h = np.clip(0.5 + 0.5 * (b - a) / blend, 0, 1)
    return b + (a - b) * h - blend * h * (1 - h)


def carve(a, b, blend):
    return -join(-a, b, blend)


def both(shape, p, blend):
    """Blend a volume with its mirror image so the midline stays smooth."""
    return join(shape(p), shape(mirrored(p)), blend)


def skin(p):
    """Signed distance to the bare head, before the lid edges and lips are added."""
    p = np.asarray(p, dtype=float)
    d = ellipsoid(p, (0, 1.768, 0.055), (0.230, 0.243, 0.276))
    d = join(d, ellipsoid(p, (0, 1.778, 0.191), (0.188, 0.190, 0.158)), 0.079)
    d = join(d, ellipsoid(p, (0, 1.620, 0.155), (0.158, 0.180, 0.189)), 0.09)
    # The sides fill out to meet the hair where it covers the ears.
    d = join(d, both(lambda q: ellipsoid(q, (0.134, 1.711, 0.041), (0.086, 0.131, 0.121)), p, 0.05), 0.058)
    # Sweep one rounded volume along the mandible. The front of the arch
    # forms the chin and the sides rise smoothly into the jaw angles.
    x, y, z = p.T
    angle = np.clip(np.arctan2(x / 0.111, (z - 0.090) / 0.180), -1.42, 1.42)
    side = np.sin(angle)
    turn = 1 - np.cos(angle)
    axis = np.stack([0.110 * side, 1.455 + 0.110 * turn, 0.269 - 0.179 * turn], axis=1)
    offset = (p - axis) * [1.0, 1.05, 0.90]
    jaw = np.linalg.norm(offset, axis=1) - (0.047 - 0.017 * turn)
    d = join(d, jaw, 0.064)
    d = join(d, both(lambda q: ellipsoid(q, (0.100, 1.617, 0.203), (0.079, 0.093, 0.091)), p, 0.05), 0.085)
    d = join(d, ellipsoid(p, (0, 1.36, 0.026), (0.125, 0.62, 0.127)), 0.074)
    d = join(d, ellipsoid(p, (0, 1.522, 0.264), (0.115, 0.067, 0.075)), 0.049)
    # Brow ridge, then the hollow each eye sits in.
    brows = both(lambda q: capsule(q, (0.048, 1.759, 0.306), (0.157, 1.751, 0.259), 0.027, 0.019), p, 0.03)
    d = join(d, brows, 0.045)
    d = carve(d, both(lambda q: sphere(q, (0.096, 1.693, 0.391), 0.094), p, 0.02), 0.05)
    d = join(d, both(lambda q: sphere(q, EYE, EYE_RADIUS + LID), p, 0.01), 0.022)
    d = carve(d, sphere(p, (0, 1.70, 0.423), 0.083), 0.035)
    nose = capsule(p, (0, 1.708, 0.320), (0, 1.630, 0.350), 0.019, 0.023)
    nose = join(nose, sphere(p, (0, 1.608, 0.370), 0.027), 0.023)
    nose = join(nose, both(lambda q: sphere(q, (0.027, 1.590, 0.352), 0.0185), p, 0.012), 0.019)
    nose = join(nose, capsule(p, (0, 1.588, 0.367), (0, 1.563, 0.343), 0.014), 0.012)
    d = join(d, nose, 0.021)
    d = carve(d, both(lambda q: sphere(q, (0.021, 1.579, 0.368), 0.0085), p, 0.004), 0.007)
    # Fold between the lower lip and the chin.
    d = carve(d, capsule(p, (-0.03, 1.467, 0.344), (0.03, 1.467, 0.344), 0.020), 0.014)
    return d


def gradient(p, step=1e-4):
    offsets = np.eye(3) * step
    return np.stack([(skin(p + o) - skin(p - o)) / (2 * step) for o in offsets], axis=1)


def project(p, steps=8):
    """Move points to the nearest part of the skin."""
    p = np.array(p, dtype=float)
    for _ in range(steps):
        g = gradient(p)
        p -= (skin(p) / np.maximum((g * g).sum(1), 1e-9))[:, None] * g
    return p


def raycast(origins, directions, reach=0.8, step=0.003):
    """Outermost skin point on each ray, searching back from origin + reach."""
    origins, directions = np.asarray(origins, dtype=float), np.asarray(directions, dtype=float)
    near = np.full(len(origins), reach)
    far = near.copy()
    inside = np.zeros(len(origins), dtype=bool)
    while True:
        active = np.flatnonzero(~inside & (near > 0))
        if not len(active):
            break
        hit = skin(origins[active] + directions[active] * near[active, None]) < 0
        inside[active[hit]] = True
        far[active[~hit]] = near[active[~hit]]
        near[active[~hit]] -= step
    near = np.maximum(near, 0)
    for _ in range(14):
        middle = (near + far) / 2
        outside = skin(origins + directions * middle[:, None]) > 0
        far = np.where(outside, middle, far)
        near = np.where(outside, near, middle)
    return origins + directions * ((near + far) / 2)[:, None]


def depth(x, y):
    """Front surface of the skin at frontal positions."""
    x, y = np.broadcast_arrays(np.asarray(x, dtype=float), np.asarray(y, dtype=float))
    origins = np.stack([x.ravel(), y.ravel(), np.full(x.size, -0.2)], axis=1)
    return raycast(origins, np.tile([0.0, 0.0, 1.0], (x.size, 1)))[:, 2].reshape(x.shape)


# Topology: half the head, from the front midline (column 0) round to the back.
# Columns crowd toward the nose and lips; rows crowd around the eyes and mouth.

COLUMNS = np.radians([
    0, 2, 4, 6, 8, 10, 12, 14.2, 17.2, 20.5, 24, 27.8, 32, 36.7, 42,
    45, 48, 51.2, 54.5, 58, 60, 62, 64, 66, 68, 70, 72, 74, 77, 83, 91, 101, 114, 129, 145, 162, 180,
])
# Elevation of each row above the jaw; the rows below fan out from the neck.
JAW_ROWS = 11
ROWS = np.radians([
    -40.2, -38.8, -37.4, -36.0, -34.6, -33.2, -32.0, -30.8, -29.5, -28.2,
    -27.25, -26.3, -25.35, -24.4, -23.45, -22.5, -21.6, -20.7,
    -19.38, -18.07, -16.75, -15.44, -14.13, -12.81, -11.50, -10.18, -7.55, -4.92, -2.29, 0.34, 2.97, 5.6,
    9, 12.5, 16, 19.5, 23, 26.5, 30, 33.5, 37, 40.5, 44, 48, 52,
])
EYE_CELLS = (3, 14, 30, 42)  # Columns and rows bounding the eye opening.
MOUTH_CELLS = (10, 10, 22)  # Last column, then first and last row of the mouth.


def directions(azimuth, elevation):
    return np.stack([
        np.sin(azimuth) * np.cos(elevation), np.sin(elevation), np.cos(azimuth) * np.cos(elevation),
    ], axis=-1)


def eyelid_curves():
    """Upper and lower lid edges across the eye, relative to EYE_OPENING."""
    u = np.linspace(0, 1, 400)
    across = (u - 0.5) * EYE_WIDTH
    # Offset the two arcs. The high point is nearer the nose than the
    # low point, even after the gradual rise to the outer corner.
    corners = -0.012 + 0.014 * u
    upper = corners + 0.0295 * np.sin(np.pi * u ** 0.75) ** 1.03
    lower = corners - 0.0156 * np.sin(np.pi * u ** 1.40) ** 0.84
    return across, upper, lower


def eyelid_edges(count):
    """Both lid edges from the inner to the outer corner, evenly spaced along each."""
    across, upper, lower = eyelid_curves()

    def resample(height):
        length = np.r_[0, np.cumsum(np.hypot(np.diff(across), np.diff(height)))]
        at = np.linspace(0, length[-1], count + 1)
        return np.stack([np.interp(at, length, across), np.interp(at, length, height)], axis=1)

    return resample(upper), resample(lower)


def on_eyeball(frontal, radius):
    offset = frontal - EYE[:2]
    z = EYE[2] + np.sqrt(np.maximum(radius ** 2 - (offset ** 2).sum(1), 1e-8))
    return np.c_[frontal, z]


def lip_rings(t, upper):
    """Border, slope, fullest point and contact line at t from centre to corner."""
    t = np.asarray(t, dtype=float)
    corner = smoothstep(0.72, 1.0, t)
    x = MOUTH_HALF_WIDTH * (1 - (1 - t) ** 1.15)
    line = MOUTH - 0.0011 * np.exp(-(t / 0.25) ** 2) + 0.0045 * t ** 2.5 + 0.0007 * np.exp(-((t - 0.4) / 0.23) ** 2)
    if upper:
        height = 0.032 * (1 - t ** 2.5) ** 1.28 - 0.005 * np.exp(-(t / 0.20) ** 2)
        fullness = 0.011 * (1 - t ** 2) ** 1.08 + 0.001 * np.exp(-(t / 0.2) ** 2)
        side = 1
    else:
        height = 0.0315 * (1 - t ** 3.0) ** 1.27
        fullness = 0.012 * (1 - t ** 2) ** 1.08
        side = -1
    height = np.maximum(height, 0.0035)
    rings = []
    # Share of the lip height, forward bulge and outward spread at the corner.
    for rise, bulge, spread in ((1.0, 0.0, 0.009), (0.61, 0.76, 0.007), (0.29, 1.0, 0.004), (0.0, 0.0, 0.0)):
        px = x + spread * corner
        # At zero rise the two rims coincide exactly, with separate
        # vertices so the jaw can part them without a crack at rest.
        # The last vertex belongs to both halves. Round the rim into the
        # commissure so the outside folds cannot cross when the smile lifts.
        py = line + side * height * rise * (1 - 0.45 * corner) * (1 - smoothstep(0.94, 1, t))
        # Upper and lower volumes differ, but both turn in to one depth
        # along the closed mouth. Matching only their heights leaves a slit.
        projection = fullness * bulge if rise else 0.006 * (1 - t ** 2) - 0.002
        pz = depth(px, py) + projection - 0.002 * corner
        rings.append(np.stack([px, py, pz], axis=1))
    return rings


def build_surface(neck_ring):
    """Quad skin for the whole head above neck_ring, an ordered loop in head space."""
    columns, rows = len(COLUMNS), JAW_ROWS + len(ROWS)
    last = columns - 1
    # The neck loop, averaged across the midline and evenly spaced.
    around = np.arctan2(neck_ring[:, 0], neck_ring[:, 2] - NECK_AXIS)
    order = np.argsort(around)
    wrapped = np.r_[around[order] - 2 * np.pi, around[order], around[order] + 2 * np.pi]
    radius = np.tile(np.hypot(neck_ring[order, 0], neck_ring[order, 2] - NECK_AXIS), 3)
    height = np.tile(neck_ring[order, 1], 3)
    even = np.linspace(0, np.pi, columns)
    ring_radius = (np.interp(even, wrapped, radius) + np.interp(-even, wrapped, radius)) / 2
    ring_height = (np.interp(even, wrapped, height) + np.interp(-even, wrapped, height)) / 2
    bottom = np.stack([ring_radius * np.sin(even), ring_height, NECK_AXIS + ring_radius * np.cos(even)], axis=1)
    toward = bottom - CENTER
    bottom_azimuth = np.arctan2(toward[:, 0], toward[:, 2])
    bottom_azimuth[[0, last]] = 0, np.pi
    bottom_elevation = np.arctan2(toward[:, 1], np.hypot(toward[:, 0], toward[:, 2]))

    azimuth = np.empty((columns, rows))
    elevation = np.empty((columns, rows))
    uniform = np.linspace(0, np.pi, columns)
    # Behind the face the rows spread evenly between the neck and the crown.
    behind = smoothstep(math.radians(42), math.radians(105), COLUMNS)
    for j in range(rows):
        if j < JAW_ROWS:
            share = (j + 1) / (JAW_ROWS + 1)
            azimuth[:, j] = bottom_azimuth + (COLUMNS - bottom_azimuth) * share
            elevation[:, j] = bottom_elevation + (ROWS[0] - bottom_elevation) * share
        else:
            spread = smoothstep(EYE_CELLS[3], rows - 1, j)
            azimuth[:, j] = COLUMNS + (uniform - COLUMNS) * spread
            elevation[:, j] = ROWS[j - JAW_ROWS]
        even_rows = bottom_elevation + (ROWS[-1] - bottom_elevation) * (j + 1) / rows
        elevation[:, j] += (even_rows - elevation[:, j]) * behind
    grid = raycast(np.tile(CENTER, (columns * rows, 1)), directions(azimuth, elevation).reshape(-1, 3))
    grid = grid.reshape(columns, rows, 3)
    grid[[0, last], :, 0] = 0

    points, quads, tags = [], [], {}

    def add(new):
        start = len(points)
        points.extend(np.asarray(new, dtype=float).reshape(-1, 3))
        return np.arange(start, len(points))

    e0, e1, f0, f1 = EYE_CELLS
    m1, n0, n1 = MOUTH_CELLS
    index = -np.ones((columns, rows), dtype=int)
    for i in range(columns):
        for j in range(rows):
            in_eye = e0 < i < e1 and f0 < j < f1
            in_mouth = i < m1 and n0 < j < n1
            if not (in_eye or in_mouth):
                index[i, j] = add(grid[i, j])[0]
    for i in range(last):
        for j in range(rows - 1):
            if (e0 <= i < e1 and f0 <= j < f1) or (i < m1 and n0 <= j < n1):
                continue
            quads.append((index[i, j], index[i + 1, j], index[i + 1, j + 1], index[i, j + 1]))
    tags["grid"] = index

    # Eyelids: from the outer corner over the upper lid to the inner corner and back.
    middle = (f0 + f1) // 2
    loop = [(e1, j) for j in range(middle, f1)] + [(i, f1) for i in range(e1, e0, -1)]
    loop += [(e0, j) for j in range(f1, f0, -1)] + [(i, f0) for i in range(e0, e1)]
    loop += [(e1, j) for j in range(f0, middle)]
    socket = np.array([index[i, j] for i, j in loop])
    half = len(loop) // 2
    upper, lower = eyelid_edges(half)
    edge = np.r_[upper[::-1], lower[1:-1]] + EYE_OPENING
    outward = edge - edge.mean(0)
    outward /= np.linalg.norm(outward, axis=1)[:, None]
    rim = np.array([points[i][:2] for i in socket])
    rings = [socket]
    for share in (0.62, 0.30):
        frontal = rim + (edge + outward * 0.0035 - rim) * (1 - share)
        rings.append(add(np.c_[frontal, depth(frontal[:, 0], frontal[:, 1])]))
    rings.append(add(on_eyeball(edge + outward * 0.0035, EYE_RADIUS + LID)))
    rings.append(add(on_eyeball(edge, EYE_RADIUS - 0.0015)))
    for outer, inner in zip(rings, rings[1:]):
        for s in range(len(loop)):
            n = (s + 1) % len(loop)
            quads.append((outer[s], outer[n], inner[n], inner[s]))
    tags["eye_rings"] = np.array(rings)
    tags["eye_upper"] = np.arange(len(loop)) <= half

    # Lips: from the top midline round the corner to the bottom midline.
    path = [(i, n1) for i in range(m1)] + [(m1, j) for j in range(n1, n0, -1)]
    path += [(i, n0) for i in range(m1, -1, -1)]
    around_mouth = np.array([index[i, j] for i, j in path])
    corner = len(path) // 2
    t = np.r_[np.arange(corner + 1), np.arange(corner - 1, -1, -1)] / corner
    lips = [np.r_[a, b] for a, b in zip(lip_rings(t[:corner + 1], True), lip_rings(t[corner + 1:], False))]
    for ring in lips:
        ring[[0, -1], 0] = 0
    rim = np.array([points[i] for i in around_mouth])
    blend = rim[:, :2] + (lips[0][:, :2] - rim[:, :2]) * 0.5
    blend[[0, -1], 0] = 0
    rings = [around_mouth, add(np.c_[blend, depth(blend[:, 0], blend[:, 1])])]
    rings += [add(ring) for ring in lips]
    for outer, inner in zip(rings, rings[1:]):
        for s in range(len(path) - 1):
            quads.append((outer[s], outer[s + 1], inner[s + 1], inner[s]))
    tags["lip_rings"] = np.array(rings)
    tags["lip_t"] = t
    tags["lip_upper"] = np.arange(len(path)) <= corner

    # Crown: a square patch closes the top ring without a pole.
    side = last // 4
    top_row = rows - 1
    cap = -np.ones((side + 1, 2 * side + 1), dtype=int)
    for i in range(columns):
        a, b = (i, 0) if i <= side else (side, i - side) if i <= 3 * side else (last - i, 2 * side)
        cap[a, b] = index[i, top_row]
    rim = {(a, b): np.array(points[cap[a, b]])
           for a in range(side + 1) for b in range(2 * side + 1) if cap[a, b] >= 0}
    crown = project(np.array([[0.0, 2.2, 0.03]]))[0]
    front, back = rim[(0, 0)], rim[(0, 2 * side)]
    inner = []
    for a in range(side):
        for b in range(1, 2 * side):
            u, v = a / side, b / (2 * side)
            # Blend the two pairs of opposite edges, less the corners (a Coons patch).
            midline = front + (back - front) * v
            midline[1] = crown[1] - (crown[1] - front[1]) * (2 * v - 1) ** 2
            across = (1 - u) * midline + u * rim[(side, b)]
            along = (1 - v) * rim[(a, 0)] + v * rim[(a, 2 * side)]
            corners = ((1 - u) * (1 - v) * front + u * (1 - v) * rim[(side, 0)]
                       + (1 - u) * v * back + u * v * rim[(side, 2 * side)])
            inner.append(across + along - corners)
            cap[a, b] = -2
    cap[cap == -2] = add(project(np.array(inner)))
    for a in range(side):
        for b in range(2 * side):
            quads.append((cap[a, b], cap[a, b + 1], cap[a + 1, b + 1], cap[a + 1, b]))

    points = np.array(points)
    quads = np.array(quads)
    # Mirror across the midline, sharing the vertices that lie on it.
    on_midline = np.abs(points[:, 0]) < 1e-6
    points[on_midline, 0] = 0
    mirror = np.arange(len(points))
    mirror[~on_midline] = len(points) + np.arange((~on_midline).sum())
    surface = {
        "points": np.r_[points, mirrored(points[~on_midline])],
        "quads": np.r_[quads, mirror[quads][:, ::-1]],
        "mirror": np.r_[mirror, np.flatnonzero(~on_midline)],
        "half": len(points),
        "tags": tags,
    }
    relax(surface)
    # Define a fold between the upper lid and the brow bone.
    for loop in (tags["eye_rings"], mirror[tags["eye_rings"]]):
        arch = np.sin(np.linspace(0, np.pi, half + 1))
        surface["points"][loop[2, :half+1], 2] -= 0.006 * arch
        surface["points"][loop[1, :half+1], 2] += 0.002 * arch
    # Fair the lower cheek into the arch, especially where the side of
    # the jaw turns under the chin. Protect the lip rings and neck seam.
    x, y, z = surface["points"].T
    lateral = smoothstep(0.055, 0.125, np.abs(x))
    amount = smoothstep(1.47 + 0.15 * lateral, 1.427 + 0.055 * lateral, y)
    amount *= smoothstep(0.135, 0.208, np.hypot(x, z - NECK_AXIS))
    amount *= smoothstep(0.045, 0.14, z)
    for loop in (tags["lip_rings"], mirror[tags["lip_rings"]]):
        amount[loop[1:]] = 0
    quads = surface["quads"]
    edges = np.vstack((quads[:, :2], quads[:, 1:3], quads[:, 2:], quads[:, [3, 0]]))
    edges = np.unique(np.vstack((edges, edges[:, ::-1])), axis=0)
    a, b = edges.T
    points = surface["points"]
    degree = np.bincount(a, minlength=len(points))
    for _ in range(5):
        neighbours = np.zeros_like(points)
        np.add.at(neighbours, a, points[b])
        points += 0.43 * amount[:, None] * (neighbours / degree[:, None] - points)
    fit_neck(points, neck_ring)
    return surface


def relax(surface, rounds=12):
    """Even out the grid along the skin, leaving the lid and lip edges where they were built."""
    points, quads, tags = surface["points"], surface["quads"], surface["tags"]
    half, partner = surface["half"], surface["mirror"]
    count = len(points)
    edges = np.sort(np.r_[quads[:, [0, 1]], quads[:, [1, 2]], quads[:, [2, 3]], quads[:, [3, 0]]], axis=1)
    edges = np.unique(edges, axis=0)
    fixed = np.zeros(count, dtype=bool)
    fixed[tags["eye_rings"][2:].ravel()] = True
    fixed[tags["lip_rings"][2:].ravel()] = True
    fixed[tags["grid"][:, 0]] = True
    fixed |= fixed[partner]
    midline = partner == np.arange(count)
    free = ~fixed
    degree = np.bincount(edges.ravel(), minlength=count)[:, None]
    for _ in range(rounds):
        total = np.zeros_like(points)
        np.add.at(total, edges[:, 0], points[edges[:, 1]])
        np.add.at(total, edges[:, 1], points[edges[:, 0]])
        target = points + 0.5 * (total / degree - points)
        target[midline, 0] = 0
        points[free] = project(target[free], steps=3)
        points[midline, 0] = 0
    points[half:] = mirrored(points[:half][partner[:half] != np.arange(half)])
    return surface


def fit_neck(points, neck_ring):
    """Ease the skin onto the neck loop, which sits a little inside or outside the form."""
    turn = np.arctan2(neck_ring[:, 0], neck_ring[:, 2] - NECK_AXIS)
    order = np.argsort(turn)
    wrapped = np.r_[turn[order] - 2 * np.pi, turn[order], turn[order] + 2 * np.pi]
    gap = np.tile(skin(neck_ring)[order], 3)
    around = np.arctan2(points[:, 0], points[:, 2] - NECK_AXIS)
    # Average both sides and a short arc, so single loop vertices leave no dents.
    arc = np.radians(np.linspace(-14, 14, 9))
    offset = np.mean([np.interp(sign * around + a, wrapped, gap) for sign in (1, -1) for a in arc], axis=0)
    distance = np.linalg.norm(points[:, None] - neck_ring[None], axis=2).min(1)
    normal = gradient(points)
    normal /= np.linalg.norm(normal, axis=1)[:, None]
    midline = np.abs(points[:, 0]) < 1e-9
    points += normal * (offset * smoothstep(0.09, 0.0, distance))[:, None]
    points[midline, 0] = 0


# Expressions: offsets for the four shape keys, authored on one half.

CLOSED_LID = 0.265  # Where the lids meet, as a share of the open eye above the lower lid.
LASH_DROOP = 0.6  # How far the lashes tip downward on closed lids.


def mirror_field(surface, half_values):
    """Copy values authored on one half to the other, flipping the across component."""
    half, partner = surface["half"], surface["mirror"]
    full = np.zeros((len(surface["points"]), 3))
    full[:half] = half_values
    side = np.flatnonzero(partner[:half] != np.arange(half))
    full[partner[side]] = mirrored(half_values[side])
    full[np.flatnonzero(partner[:half] == np.arange(half)), 0] = 0
    return full


def reseat_lids(surface, rest, delta):
    """Keep both lid edges on the eyeball after a frontal move."""
    rings = surface["tags"]["eye_rings"]
    for ring, radius in ((rings[3], EYE_RADIUS + LID), (rings[4], EYE_RADIUS - 0.0015)):
        moved = rest[ring, :2] + delta[ring, :2]
        delta[ring, 2] = on_eyeball(moved, radius)[:, 2] - rest[ring, 2]


def expressions(surface):
    """Offsets of every skin vertex for each facial shape key."""
    tags, half = surface["tags"], surface["half"]
    rest = surface["points"][:half]
    x, y, z = rest.T
    rings, upper_lid = tags["eye_rings"], tags["eye_upper"]
    lips, lip_t, upper_lip = tags["lip_rings"], tags["lip_t"], tags["lip_upper"]
    seam = smoothstep(0, 3, np.arange(tags["grid"].shape[1]))  # Nothing moves where the neck joins.
    hold = np.ones(half)
    hold[tags["grid"][tags["grid"] >= 0]] = np.broadcast_to(seam, tags["grid"].shape)[tags["grid"] >= 0]
    result = {}

    # Blink: both lids travel to one line low in the eye.
    delta = np.zeros_like(rest)
    across, upper, lower = eyelid_curves()
    closed = lower + CLOSED_LID * (upper - lower)
    edge = rest[rings[4], :2]
    meet = np.c_[edge[:, 0], EYE_OPENING[1] + np.interp(edge[:, 0] - EYE_OPENING[0], across, closed)]
    # The upper lid closes just over the lower one, both in front of the eye.
    overlap = np.c_[np.zeros(len(meet)), np.where(upper_lid, -0.0008, 0.0008)]
    closed_edge = on_eyeball(meet + overlap, EYE_RADIUS)
    closed_edge[:, 2] += np.where(upper_lid, 0.0024, 0.0012)
    delta[rings[4]] = closed_edge - rest[rings[4]]
    outer = meet + np.c_[np.zeros(len(meet)), np.where(upper_lid, 0.0035, -0.0035)]
    delta[rings[3]] = on_eyeball(outer, EYE_RADIUS + LID) - rest[rings[3]]
    travel = outer - rest[rings[3], :2]
    for ring, share in ((rings[2], 0.62), (rings[1], 0.27)):
        moved = rest[ring, :2] + travel * share
        delta[ring, :2] = moved - rest[ring, :2]
        delta[ring, 2] = depth(moved[:, 0], moved[:, 1]) - depth(rest[ring, 0], rest[ring, 1])
    # The upper fold unfolds as the lid covers the cornea and catchlights.
    fold = rings[2][upper_lid]
    delta[fold, 2] += 0.007 * np.sin(np.linspace(0, np.pi, len(fold)))
    result["Blink"] = delta

    # SoftSmile: corners up and out, cheeks lifted into the lower lids.
    delta = np.zeros_like(rest)
    corner = rest[lips[5][len(lip_t) // 2]]
    pull = np.exp(-(((x - corner[0]) / 0.04) ** 2 + ((y - corner[1]) / 0.036) ** 2))
    delta += pull[:, None] * np.array([0.0068, 0.013, -0.0045])
    # Keep both contact edges together as the corners rise. The jaw
    # control opens the smile independently during the greeting.
    travel = lip_t ** 1.82
    lift = 0.0052 + 0.0097 * (travel + (1 - travel) * smoothstep(0.78, 1.0, lip_t))
    smile = np.stack([0.0065 * lip_t, lift, -0.004 * lip_t ** 2], axis=1)
    delta[lips[1]] = 0.5 * (delta[lips[1]] + smile)
    delta[lips[2:]] = smile
    cheek = np.exp(-(((x - 0.118) / 0.062) ** 2 + ((y - 1.588) / 0.05) ** 2)) * smoothstep(0.16, 0.26, z)
    delta += cheek[:, None] * np.array([0.001, 0.0105, 0.0045])
    delta[:, 1] += 0.004 * np.exp(-(((x - EYE_OPENING[0]) / 0.075) ** 2 + ((y - 1.652) / 0.022) ** 2))
    lower_edge = np.r_[rings[3][~upper_lid], rings[4][~upper_lid]]
    # Keep the corners of the eyelids together as the cheek rises.
    curve = (rest[lower_edge, 0] - EYE_OPENING[0]) / (0.5 * EYE_WIDTH)
    delta[lower_edge, 1] += 0.003 * np.maximum(0, 1 - curve ** 2)
    reseat_lids(surface, rest, delta)
    result["SoftSmile"] = delta

    # Singing: the jaw carries the lower lip and chin down; the mouth rounds.
    delta = np.zeros_like(rest)
    jaw = smoothstep(0.16, 0.06, x) * smoothstep(1.51, 1.478, y) * smoothstep(0.085, 0.211, z)
    angle = 0.146 * jaw
    height, depth_from_hinge = y - 1.558, z - 0.090
    delta[:, 1] = (np.cos(angle) - 1) * height - np.sin(angle) * depth_from_hinge
    delta[:, 2] = np.sin(angle) * height + (np.cos(angle) - 1) * depth_from_hinge
    delta[:, 1] += 0.004 * np.exp(-((x / 0.05) ** 2 + ((y - 1.532) / 0.02) ** 2)) * (y > MOUTH)
    narrow = np.exp(-(((x - corner[0]) / 0.04) ** 2 + ((y - corner[1]) / 0.04) ** 2))
    delta[:, 0] -= 0.008 * narrow
    delta[:, 1] -= 0.004 * narrow
    # Let the lower lip follow the jaw across its width. Round the opening
    # near the corners and carry both corners down together as the jaw drops.
    inward = -0.010 * lip_t ** 1.5
    arc = (1 - lip_t ** 2.55) ** 1.20
    drop = -0.008 * lip_t ** 2
    top = np.stack([inward, 0.010 * arc + drop, 0.002 * (1 - lip_t ** 2)], axis=1)
    under = np.stack([inward, -0.033 * arc + drop, -0.008 * (1 - lip_t ** 2)], axis=1)
    shaped = np.where(upper_lip[:, None], top, under)
    delta[lips[1]] = 0.5 * (delta[lips[1]] + shaped)
    delta[lips[2:]] = shaped
    delta[x < 1e-9, 0] = 0
    result["Singing"] = delta

    # Wonder: brows and upper lids rise.
    delta = np.zeros_like(rest)
    brow = np.exp(-(((x - 0.118) / 0.09) ** 2 + ((y - 1.80) / 0.045) ** 2)) * smoothstep(0.18, 0.27, z)
    delta[:, 1] += 0.012 * brow
    delta[:, 1] += 0.005 * np.exp(-(((x - EYE_OPENING[0]) / 0.075) ** 2 + ((y - 1.742) / 0.02) ** 2))
    upper_edge = np.r_[rings[3][upper_lid], rings[4][upper_lid]]
    centre = 1 - ((rest[upper_edge, 0] - EYE_OPENING[0]) / (EYE_WIDTH / 2)) ** 2
    delta[upper_edge, 1] = 0.009 * np.clip(centre, 0, 1) ** 0.6
    delta[lower_edge, 1] = 0
    reseat_lids(surface, rest, delta)
    result["Wonder"] = delta

    return {name: mirror_field(surface, value * hold[:, None]) for name, value in result.items()}


# Features: eyes, lashes and the inside of the mouth, colored per vertex (linear RGB).

def eyeball(side):
    """Front of one eye with a painted iris. side is +1 or -1 across the face."""
    flip = np.array([side, 1, 1])
    centre = EYE * flip
    gaze = GAZE * flip / np.linalg.norm(GAZE)
    right = np.cross([0, 1, 0], gaze)
    right /= np.linalg.norm(right)
    above = np.cross(gaze, right)
    segments = 52
    around = np.arange(segments) * 2 * np.pi / segments
    height = np.sin(around)[:, None]
    iris_angle = math.asin(IRIS / EYE_RADIUS)

    def ring(angle):
        rim = np.cos(around)[:, None] * right + np.sin(around)[:, None] * above
        return centre + EYE_RADIUS * (math.cos(angle) * gaze + math.sin(angle) * rim)

    def iris(share, intensity):
        # Radial fibres against a dark outer ring, in the shadow of the top lid.
        phase = around + 0.019 * share + 0.12 * side
        fibres = 1 + 0.24 * np.sin(23 * phase) + 0.16 * np.cos(11 * phase + share) + 0.10 * np.sin(17 * phase + 1.7 * share)
        # A soft pool of light opposite the corneal reflection. Keep the
        # blue of the icon over the slate and honey tones of the study.
        facing = 0.5 - 0.43 * height - 0.19 * np.cos(around)[:, None]
        light = (0.079 + 0.921 * facing ** 1.46) * fibres[:, None]
        pigment = mix([0.094, 0.136, 0.153], [0.044, 0.142, 0.260], smoothstep(0, 0.56, share))
        return intensity * light * pigment

    def white(points):
        # Contact shadows at both corners and under the lash line.
        u = (side * points[:, 0] - EYE_OPENING[0]) / (EYE_WIDTH / 2)
        y = points[:, 1] - EYE_OPENING[1]
        lid = 0.025 * np.sqrt(np.maximum(0, 1 - u ** 2)) + 0.007 * u
        shade = 0.056 + 0.209 * smoothstep(-0.003, 0.037, lid - y)
        shade *= 1 - 0.57 * smoothstep(0.56, 1.04, np.abs(u))
        inner = smoothstep(-0.50, -1.02, u)
        return mix(shade[:, None] * [1.0, 0.89, 0.81], [0.31, 0.115, 0.108], inner * 0.80)

    pupil = np.tile([0.001, 0.002, 0.004], (segments, 1))
    rim = np.tile([0.006, 0.014, 0.022], (segments, 1))
    points, colors, faces = [centre + EYE_RADIUS * gaze], [pupil[0]], []
    first = 1 + np.arange(segments)
    points.extend(ring(0.49 * iris_angle))
    colors.extend(pupil)
    faces += [(0, first[i], first[(i + 1) % segments]) for i in range(segments)]
    stops = [(0.49, pupil), (0.53, iris(0, 0.46)), (0.64, iris(0.4, 0.93)), (0.79, iris(0.65, 1.10)),
             (0.89, iris(1, 0.69)), (0.97, rim), (1.035, rim)]
    bands = [(a * iris_angle, b * iris_angle, ca, cb) for (a, ca), (b, cb) in zip(stops, stops[1:])]
    # End the sclera inside the socket, beyond the widest lid opening.
    whites = np.radians([math.degrees(1.035 * iris_angle), 33, 44, 59])
    bands += [(a, b, None, None) for a, b in zip(whites, whites[1:])]
    for start, end, inner_color, outer_color in bands:
        inner, outer = ring(start), ring(end)
        a = len(points) + np.arange(segments)
        b = a + segments
        points.extend(inner)
        points.extend(outer)
        colors.extend(white(inner) if inner_color is None else inner_color)
        colors.extend(white(outer) if outer_color is None else outer_color)
        faces += [(a[i], b[i], b[(i + 1) % segments], a[(i + 1) % segments]) for i in range(segments)]

    # Catchlights sit on the same side of both pupils, toward the light.
    catchlights = (((0.007, 0.0075), 0.0040, (0.95, 0.97, 1.0)), ((-0.006, 0.011), 0.0015, (0.39, 0.56, 0.73)))
    for offset, size, tint in catchlights:
        middle = centre + EYE_RADIUS * gaze + np.array([offset[0], offset[1], 0])
        normal = (middle - centre) / np.linalg.norm(middle - centre)
        middle = centre + (EYE_RADIUS + 0.0012) * normal
        u = np.cross([0, 1, 0], normal)
        u /= np.linalg.norm(u)
        v = np.cross(normal, u)
        sides = 10
        turn = np.arange(sides) * 2 * np.pi / sides
        start = len(points)
        points.append(middle)
        points.extend(middle + size * (np.cos(turn)[:, None] * u + np.sin(turn)[:, None] * v))
        colors.extend(np.tile(tint, (sides + 1, 1)))
        faces += [(start, start + 1 + i, start + 1 + (i + 1) % sides) for i in range(sides)]
    return np.array(points), faces, np.array(colors)


def lashes(lid, side, droop=0.0):
    """Upper lash line along a lid edge that runs from the outer to the inner corner."""
    centre = EYE * np.array([side, 1, 1])
    count = len(lid)
    along = np.linspace(0, 1, count)
    normal = lid - centre
    normal /= np.linalg.norm(normal, axis=1)[:, None]
    away = np.c_[lid[:, :2] - [side * EYE_OPENING[0], EYE_OPENING[1] - 0.004], np.zeros(count)]
    away[:, 0] += side * 0.03 * (1 - along) ** 2
    away /= np.linalg.norm(away, axis=1)[:, None]
    fallen = np.c_[0.8 * away[:, 0], np.full(count, -0.45), np.zeros(count)]
    away = away + (fallen - away) * droop
    away /= np.linalg.norm(away, axis=1)[:, None]
    # Longest at the outer corner, closing to a point before the inner one.
    width = (0.0024 + 0.0033 * (1 - along) ** 1.1) * smoothstep(1.0, 0.82, along)
    root = lid + normal * 0.0012 - away * 0.0015 * smoothstep(1.0, 0.82, along)[:, None]
    tip = lid + away * width[:, None] + normal * (0.0012 + (0.25 + 0.5 * droop) * width[:, None])
    # The line carries past the outer corner in a short wing that stays on the skin.
    sweep = np.array([side * 0.56, 0.32 - 0.14 * droop, -0.24])
    wing = [root[0] + sweep * 0.010 + normal[0] * 0.002, tip[0] + sweep * 0.012,
            root[0] + sweep * 0.014 + normal[0] * 0.004]
    points = np.r_[root, tip, wing]
    faces = [(i, i + 1, count + i + 1, count + i) for i in range(count - 1)]
    a, b, end = 2 * count, 2 * count + 1, 2 * count + 2
    faces += [(0, count, b, a), (a, b, end)]
    # A few tapered tufts curve out from the outer third of the lash line.
    for i in range(1, 3 * count // 4):
        length = (0.015 + 0.0046 * math.sin(i * 2.71)) * (1 - along[i])
        curl = np.array([side * (0.89 - along[i] + 0.16 * math.cos(i * 3.46)), 0.94 - 1.4 * droop, 0.73])
        # A fine base avoids a sawtooth outline along the lid.
        base = 0.18 * root[i] + 0.82 * root[i + 1]
        faces.append((i, len(points), len(points) + 1))
        points = np.vstack([points, base, tip[i] + length * curl])
    return points, faces, np.tile([0.010, 0.007, 0.006], (len(points), 1))


def contact_loop(surface):
    """Vertices where the lips meet, as one loop round both halves, and which are upper."""
    line = surface["tags"]["lip_rings"][5]
    upper = surface["tags"]["lip_upper"]
    return np.r_[line, surface["mirror"][line[-2:0:-1]]], np.r_[upper, upper[-2:0:-1]]


def mouth_interior(contact, upper, upper_anchor):
    """Dark pocket behind the lips, hanging from the loop where they touch."""
    count = len(contact)
    edge = np.abs(contact[:, 0]) / np.abs(contact[:, 0]).max()
    lift = np.where(upper, 0.005, -0.008) * (1 - edge ** 2)
    first = contact * [0.92, 1, 1] + np.c_[np.zeros(count), lift, np.full(count, -0.018)]
    second = contact * [0.6, 1, 1] + np.c_[np.zeros(count), 1.6 * lift, np.full(count, -0.045)]
    back = contact.mean(0) + [0, -0.002, -0.06]
    back[0] = 0
    points = np.r_[contact, first, second, [back]]
    faces = []
    for ring in (0, count):
        faces += [(ring + i, ring + (i + 1) % count, ring + count + (i + 1) % count, ring + count + i)
                  for i in range(count)]
    faces += [(2 * count + i, 2 * count + (i + 1) % count, 3 * count) for i in range(count)]
    colors = np.r_[np.tile([0.21, 0.044, 0.041], (count, 1)), np.tile([0.07, 0.012, 0.012], (count, 1)),
                   np.tile([0.02, 0.004, 0.004], (count + 1, 1))]
    # Keep the upper teeth anchored to the skull while the lips move.
    axis = np.linspace(-1, 1, 13)
    x = 0.054 * axis
    top = upper_anchor[1] + 0.014
    z = upper_anchor[2] - 0.0065 - 0.016 * axis ** 2
    bottom = top - 0.016 + 0.0022 * axis ** 2 + 0.0004 * np.cos(4 * np.pi * axis)
    start = len(points)
    points = np.r_[points, np.c_[x, bottom, z], np.c_[x, np.full(len(x), top), z - 0.001]]
    faces.extend((i, i + 1, i + 1 + len(x), i + len(x)) for i in range(start, start + len(x) - 1))
    enamel = (1 - 0.77 * axis ** 2)[:, None] * [0.95, 0.87, 0.78]
    colors = np.r_[colors, enamel, enamel * 0.70]
    return points, faces, colors


def pointed_ear(side):
    """Nested helix, concha and back loops around a swept ear, rooted inside the temple."""
    # Lateral distance, height and depth along the outline, starting at the tip.
    edge = np.array([
        [0.319, 1.743, -0.003], [0.286, 1.720, 0.042], [0.253, 1.703, 0.092],
        [0.225, 1.686, 0.129], [0.197, 1.665, 0.147], [0.170, 1.641, 0.149],
        [0.159, 1.610, 0.148], [0.164, 1.575, 0.140], [0.182, 1.557, 0.125],
        [0.202, 1.555, 0.110], [0.220, 1.566, 0.090], [0.237, 1.586, 0.068],
        [0.255, 1.609, 0.047], [0.272, 1.631, 0.027], [0.289, 1.660, 0.012],
        [0.301, 1.692, 0.003],
    ])
    # Seat the lobe inside the narrower cheek, retaining the swept tip.
    lobe = smoothstep(1.651, 1.552, edge[:, 1])
    edge[:, 0] -= 0.022 * lobe
    edge[:, 1] += 0.014 * lobe
    edge[:, 2] -= 0.010 * lobe
    center = np.array([0.205, 1.631, 0.095])
    normal = np.array([0.77, -0.14, 0.62])
    def fold_back(p):
        sweep = smoothstep(0.196, 0.32, p[..., 0])
        return p + sweep[..., None] * np.array([-0.037, -0.019, -0.023])

    size = len(edge)
    points, faces, colors = [], [], []
    # Back to front, curling the rim inward into the shaded bowl.
    for scale, lift, shade in [(0.48, -0.026, 0.76), (0.90, -0.010, 0.90),
                               (1, 0, 1), (0.89, 0.010, 1.08), (0.74, 0.010, 1.00),
                               (0.65, 0.001, 0.69), (0.46, 0.006, 0.92), (0.28, -0.004, 0.56)]:
        start = len(points)
        ring = center + scale * (edge - center) + lift * normal
        ring = fold_back(ring)
        ring[:, 0] *= side
        points.extend(ring)
        colors.extend(np.tile(np.array([0.73, 0.33, 0.23]) * shade, (size, 1)))
        if start:
            for i in range(size):
                a, b = start + i, start + (i + 1) % size
                faces.append((a - size, b - size, b, a))
    for start, lift in ((0, -0.032), (len(points) - size, -0.006)):
        tip = len(points)
        cap = center + lift * normal
        points.append(fold_back(cap) * [side, 1, 1])
        colors.append([0.50, 0.17, 0.12])
        faces.extend((tip, start + i, start + (i + 1) % size) for i in range(size))
    return np.array(points), faces, np.array(colors)


def features(surface, points=None, droop=0.0):
    """Eyes, lashes and mouth interior fitted to the given skin positions."""
    points = surface["points"] if points is None else points
    tags, partner = surface["tags"], surface["mirror"]
    lid = tags["eye_rings"][3][tags["eye_upper"]]
    loop, upper = contact_loop(surface)
    parts = [eyeball(1), eyeball(-1), lashes(points[lid], 1, droop), lashes(points[partner[lid]], -1, droop),
             mouth_interior(points[loop], upper, surface["points"][loop[0]]), pointed_ear(1), pointed_ear(-1)]
    offsets = np.cumsum([0] + [len(p[0]) for p in parts])
    return {
        "points": np.concatenate([p[0] for p in parts]),
        "faces": [tuple(int(v) + int(offset) for v in face)
                  for part, offset in zip(parts, offsets) for face in part[1]],
        "colors": np.concatenate([p[2] for p in parts]),
        # The game's warm skin fill would tint the eyes; lashes and the mouth take none.
        "fill": np.concatenate([np.full(len(p[0]), amount) for p, amount in zip(parts, (0.44, 0.44, 0, 0, 0.10, 0.76, 0.76))]),
        # Outward reference for each vertex: eyes and lashes face away from the eyeball.
        "outward": np.concatenate([
            parts[0][0] - EYE, parts[1][0] - mirrored(EYE), parts[2][0] - EYE, parts[3][0] - mirrored(EYE),
            np.tile([0.0, 0.0, 1.0], (len(parts[4][0]), 1)),
            *(part[0] - part[0].mean(axis=0) for part in parts[5:]),
        ]),
    }


def feature_offsets(surface, offsets):
    """Shape key offsets for the features, following the skin in each expression."""
    rest = features(surface)["points"]
    return {
        name: features(surface, surface["points"] + offset, LASH_DROOP if name == "Blink" else 0.0)["points"] - rest
        for name, offset in offsets.items()
    }


# Texture: the head unwraps to a disc centred on the face, inside a free square
# of the complexion image. Detail goes to the face; the scalp shares the rim.

ATLAS = (0.004, 0.626, 0.366)  # Left, bottom and size of the square, in UV units.
FACE_AXIS = np.array([0.0, -0.33, 0.944]) / math.hypot(0.33, 0.944)
FACE_UP = np.cross(FACE_AXIS, [1.0, 0.0, 0.0])
UNWRAP_LIMIT = math.radians(150)  # Skin farther round than this is always under the hair.
UNWRAP_FALLOFF = math.radians(40)
HIDDEN_UV = (ATLAS[0] + 0.012 * ATLAS[2], ATLAS[1] + 0.012 * ATLAS[2])


def scalp(points, margin=0.0):
    """Share of each skin position that the hair always covers, optionally with a softer edge."""
    x, y, z = np.abs(points[..., 0]), points[..., 1], points[..., 2]
    # The hair parts in the middle, so the forehead shows highest there.
    hairline = 1.909 + 0.013 * np.exp(-((x - 0.047) / 0.040) ** 2) - 1.6 * np.minimum(x, 0.23) ** 2
    top = smoothstep(hairline - 0.012, hairline + 0.03, y)
    side = smoothstep(0.09 + margin, 0.01 - margin, z - 0.25 * np.maximum(y - 1.70, 0)) * smoothstep(1.47, 1.55, y)
    return np.maximum(top, side)


def unwrap(points):
    """UV for skin positions, and which of them lie past the unwrapped disc."""
    toward = points - CENTER
    toward /= np.linalg.norm(toward, axis=1)[:, None]
    angle = np.arccos(np.clip(toward @ FACE_AXIS, -1, 1))
    radius = 1 - np.exp(-np.minimum(angle, UNWRAP_LIMIT) / UNWRAP_FALLOFF)
    radius /= 1 - math.exp(-UNWRAP_LIMIT / UNWRAP_FALLOFF)
    bearing = np.stack([toward[:, 0], toward @ FACE_UP], axis=1)
    bearing /= np.maximum(np.linalg.norm(bearing, axis=1), 1e-9)[:, None]
    uv = np.array(ATLAS[:2]) + ATLAS[2] * (0.5 + 0.485 * radius[:, None] * bearing)
    return uv, angle > UNWRAP_LIMIT


def rasterize(uv, triangles, values, size):
    """Interpolate per-vertex values over the triangles' texels in a size x size image."""
    image = np.zeros((size, size, values.shape[1]))
    covered = np.zeros((size, size), dtype=bool)
    pixel = (uv - ATLAS[:2]) / ATLAS[2] * size - 0.5
    for triangle in triangles:
        a, b, c = pixel[triangle]
        low = np.maximum(np.floor(np.minimum(np.minimum(a, b), c)).astype(int) - 1, 0)
        high = np.minimum(np.ceil(np.maximum(np.maximum(a, b), c)).astype(int) + 2, size)
        if (high <= low).any():
            continue
        area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        if abs(area) < 1e-9:
            continue
        xs, ys = np.meshgrid(np.arange(low[0], high[0]), np.arange(low[1], high[1]))
        w1 = ((xs - a[0]) * (c[1] - a[1]) - (ys - a[1]) * (c[0] - a[0])) / area
        w2 = ((b[0] - a[0]) * (ys - a[1]) - (b[1] - a[1]) * (xs - a[0])) / area
        w0 = 1 - w1 - w2
        # Half a texel of overlap keeps neighbouring triangles from leaving gaps.
        inside = (w0 >= -0.02) & (w1 >= -0.02) & (w2 >= -0.02)
        if not inside.any():
            continue
        weights = np.stack([w0, w1, w2], axis=-1)[inside]
        image[ys[inside], xs[inside]] = weights @ values[triangle]
        covered[ys[inside], xs[inside]] = True
    return image, covered


def spread(image, covered, rounds=24):
    """Carry painted texels outward so filtering never picks up an unpainted neighbour."""
    for _ in range(rounds):
        total = np.zeros_like(image)
        count = np.zeros(covered.shape)
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            total += np.roll(image * covered[..., None], (dy, dx), axis=(0, 1))
            count += np.roll(covered, (dy, dx), axis=(0, 1))
        fill = ~covered & (count > 0)
        image[fill] = total[fill] / count[fill][:, None]
        covered = covered | fill
    return image, covered


def mix(a, b, amount):
    return a + (np.asarray(b) - a) * np.asarray(amount)[..., None]


# Deep, warm tones like the body paint; the game's fill light lifts them in play.
SKIN = np.array([0.833, 0.563, 0.422])
BLUSH = np.array([0.936, 0.340, 0.302])
SHADE = np.array([0.730, 0.440, 0.360])
BROW = np.array([0.30, 0.170, 0.113])
ROOTS = np.array([0.560, 0.430, 0.300])
LINER = np.array([0.130, 0.080, 0.065])


def spot(x, y, centre, size):
    """Soft-edged oval of the given half-sizes."""
    return np.exp(-(((x - centre[0]) / size[0]) ** 2 + ((y - centre[1]) / size[1]) ** 2))


def brow(x, y):
    """Coverage of one eyebrow at frontal positions."""
    s = np.clip((x - 0.035) / 0.124, 0, 1)
    arch = 1 - ((s - 0.59) / 0.60) ** 2
    line = 1.741 + 0.019 * arch - 0.012 * s ** 4
    half = 0.0127 * (1 - 0.72 * s ** 1.7)
    ends = smoothstep(0.028, 0.054, x) * smoothstep(0.161, 0.141, x)
    offset = y - line
    direction = x - offset * (0.38 + 2.8 * s)
    strokes = np.sin(direction * 1170 + 1.1 * np.sin(direction * 304))
    strokes *= 0.7 + 0.3 * np.cos(397 * x - 118 * y)
    ridge = smoothstep(half + 0.005, half - 0.005, np.abs(offset + 0.0026 * strokes))
    return ends * (0.25 * np.exp(-(offset / (half + 0.006)) ** 2) + ridge * (0.71 + 0.18 * strokes))


def fine_detail(patch, radius):
    """Isolate local pigment from the baked light and broad facial forms."""
    low = np.pad(patch, ((radius, radius), (radius, radius), (0, 0)), mode="reflect")
    size = 2 * radius + 1
    kernel = np.ones(size) / size
    for axis in (0, 1):
        low = np.apply_along_axis(lambda row: np.convolve(row, kernel, "valid"), axis, low)
    return patch - low


def body_detail(position):
    """Carry the shoulder paint's fine variation over the face without its baked lighting."""
    image = bpy.data.materials["Sabrina_Part_3"].node_tree.nodes["Image Texture"].image
    width, height = image.size
    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    # Interior of the uninterrupted skin island in the upper left of the body atlas.
    patch = pixels.reshape(height, width, 4)[::-1][71:167, 127:223, :3]
    detail = fine_detail(patch, 6)
    x, y, z = np.moveaxis(position, -1, 0)
    # Mirror the edges so the texture repeats continuously across the jaw.
    u = np.abs((x * 420 + z * 180 + 37) % 190 - 95)
    v = np.abs((y * 420 - z * 160) % 190 - 95)
    return detail[np.rint(v).astype(int), np.rint(u).astype(int)]


# Levelled frontal study, folded across the midline. The eye centres sit
# 192 pixels apart. The paint contains a coverage mask excluding the hair.
with np.load(Path(bpy.path.abspath("//sabrina_portrait.npz"))) as portrait:
    PORTRAIT = portrait["paint"].astype(float) / 255
    RELIEF = portrait["relief"].astype(float) * 1e-5


def bilinear(field, u, v):
    u = np.clip(u, 0, field.shape[1] - 1.001)
    v = np.clip(v, 0, field.shape[0] - 1.001)
    i, j = u.astype(int), v.astype(int)
    a, b = u - i, v - j
    if field.ndim == 3:
        a, b = a[..., None], b[..., None]
    top = field[j, i] * (1 - a) + field[j, i + 1] * a
    bottom = field[j + 1, i] * (1 - a) + field[j + 1, i + 1] * a
    return top * (1 - b) + bottom * b


def sample_portrait(field, x, y):
    """Project head coordinates onto the study with bilinear filtering."""
    return bilinear(field, x * 1000, 1864 - y * 1000)


def cheek_detail(x, y, z):
    """Mirror an unbroken patch of the study's cheek over the face."""
    patch = PORTRAIT[233:286, 57:120, :3]
    detail = np.clip(fine_detail(patch, 3), -0.015, 0.015)
    u = np.abs((x * 925 + z * 343) % 124 - 62)
    v = np.abs((y * 965 - z * 260) % 104 - 52)
    return bilinear(detail, u, v)


def paint(position, lip, lip_upper, lid, lid_upper, liner, neck, neck_color):
    """sRGB skin color for texels with the given interpolated vertex values."""
    x, y, z = np.abs(position[..., 0]), position[..., 1], position[..., 2]
    facing = smoothstep(0.12, 0.26, z)
    color = np.broadcast_to(SKIN, position.shape).copy()
    # The body atlas has directional light painted into the skin. Continue it
    # across the plane of the cheek, with a soft shadow below the jaw.
    jaw = smoothstep(1.53, 1.40, y) * smoothstep(0.345, 0.207, z)
    temple = smoothstep(0.28, 0.12, z) * smoothstep(1.50, 1.68, y)
    angle = 1.407 + 0.57 * (0.258 - z)
    under = smoothstep(angle + 0.051, angle - 0.033, y) * smoothstep(0.04, 0.12, z)
    color *= (1 - 0.102 * jaw - 0.060 * under - 0.058 * temple)[..., None]
    color += body_detail(position) * 1.58
    color = mix(color, [0.98, 0.78, 0.64], 0.39 * spot(x, y, (0.094, 1.639), (0.076, 0.030)) * facing)
    color = mix(color, [1.0, 0.81, 0.67], 0.48 * spot(x, y, (0, 1.617), (0.017, 0.012)) * facing)
    color = mix(color, SHADE, 0.86 * spot(x, y, (0, 1.466), (0.046, 0.011)) * facing)
    # Warmth gathers low on the face; the forehead and the bridge of the nose stay lighter.
    color = mix(color, SKIN * [1.0, 0.94, 0.92], 0.6 * smoothstep(1.66, 1.45, y))
    color = mix(color, SKIN * [1.02, 1.12, 1.15], 0.55 * spot(x, y, (0, 1.80), (0.09, 0.09)) * facing)
    color = mix(color, BLUSH, 0.95 * spot(x, y, (0.119, 1.610), (0.091, 0.057)) * facing)
    color = mix(color, BLUSH, 0.48 * spot(x, y, (0, 1.602), (0.042, 0.032)) * smoothstep(0.35, 0.40, z))
    color = mix(color, BLUSH, 0.09 * spot(x, y, (0, 1.415), (0.05, 0.03)) * facing)
    color = mix(color, SHADE * 0.50, 0.34 * spot(x, y, (0.022, 1.583), (0.0105, 0.0046)) * smoothstep(0.346, 0.363, z))
    color = mix(color, SHADE, 0.29 * spot(x, y, (0.042, 1.586), (0.009, 0.012)) * facing)
    color = mix(color, SHADE, 0.31 * spot(x, y, (0.014, 1.575), (0.018, 0.006)) * facing)
    # Reflected light on the cheekbone and the tip of the nose.
    color = mix(color, [1.0, 0.81, 0.71], 0.16 * spot(x, y, (0.105, 1.629), (0.061, 0.031)) * facing)
    color = mix(color, [1.0, 0.89, 0.81], 0.68 * spot(x, y, (0.004, 1.603), (0.010, 0.005)) * facing)
    color = mix(color, SHADE * 0.86, 0.51 * spot(x, y, (0.042, 1.683), (0.021, 0.049)) * facing)
    # Blend the study's complexion into the rounded cheek, feathering
    # out well before the silhouette, eye opening and smiling mouth.
    source = sample_portrait(PORTRAIT, x, y)
    cheek_tone = spot(x, y, (0.110, 1.583), (0.094, 0.072)) * smoothstep(1.65, 1.615, y)
    cheek_tone *= smoothstep(1.504, 1.553, y) * smoothstep(0.194, 0.272, z)
    color = mix(color, source[..., :3], 0.57 * cheek_tone * source[..., 3])
    # Soft warm and cool patches break up the smooth pigment at close range.
    # Work in surface coordinates so filtering fades them at game distance.
    signed = position[..., 0]
    variation = np.sin(364 * signed + 119 * z) * np.sin(353 * y - 220 * signed)
    variation += 0.63 * np.sin(623 * y - 347 * signed) * np.cos(537 * z + 297 * signed)
    color += (variation * facing)[..., None] * [0.005, 0.009, 0.008]
    # Carry the warm, darker half-tone below the eye out over the side of
    # the cheek. Keep the centre of the chin and the nose in the light.
    hollow = spot(x, y, (0.131, 1.553), (0.054, 0.062))
    color *= 1 - (0.085 * hollow * facing)[..., None]
    color *= 1 - (0.061 * cheek_tone)[..., None] * [0.62, 1.0, 1.22]
    # Fine freckles across the bridge and cheeks. Vary position and size by cell.
    u, v = position[..., 0] / 0.014, (y - 1.623) / 0.012
    seed = np.floor(u) * 47 + np.floor(v) * 183
    jitter = np.sin(seed * 19.13) * 0.31
    dist = (u % 1 - 0.5 - jitter) ** 2 + (v % 1 - 0.5 - 0.30 * np.cos(seed * 1.7)) ** 2
    dots = np.exp(-dist / 0.019) * (0.5 + 0.5 * np.sin(seed * 7.31))
    belt = spot(x, y, (0.076, 1.628), (0.107, 0.024))
    color = mix(color, [0.96, 0.268, 0.218], 0.252 * belt * facing)
    color = mix(color, [0.51, 0.216, 0.127], 0.60 * dots * belt * facing)
    # A few pale flecks in the sunlit part of the blush, as in the icon.
    flecks = np.exp(-dist / 0.022) * (0.5 - 0.5 * np.sin(seed * 7.31))
    color = mix(color, [1.0, 0.88, 0.72], 0.44 * flecks * belt * facing)
    # Diffuse reflected light on the cheek, interrupted by the freckles.
    cheek = spot(x, y, (0.109, 1.621), (0.028, 0.012))
    color = mix(color, [1.0, 0.811, 0.681], 0.14 * cheek * (1 - dots) * facing)
    # Eyes: a soft socket, the fold above the lid and the line the lashes grow from.
    color = mix(color, SHADE, 0.81 * spot(x, y, (0.095, 1.698), (0.083, 0.059)) * facing)
    color = mix(color, SHADE * 0.86, 0.46 * np.exp(-((lid - 0.65) / 0.082) ** 2) * lid_upper)
    # The lid's thickness faces the eye; it is shaded, not lined.
    color = mix(color, [0.26, 0.10, 0.06], 0.45 * smoothstep(0.52, 0.92, lid) * lid_upper)
    color = mix(color, LINER, smoothstep(0.84, 0.97, lid) * liner * (1 - 0.55 * smoothstep(1.02, 1.15, lid)))
    color = mix(color, SHADE * [0.90, 0.80, 0.80], 0.94 * smoothstep(0.69, 0.97, lid) * (1 - lid_upper))
    color = mix(color, [0.51, 0.24, 0.19], 0.8 * smoothstep(1.03, 1.12, lid) * (1 - lid_upper))
    # A soft lash shadow and the two dimples at the mouth corners.
    color = mix(color, [0.48, 0.21, 0.13], 0.67 * spot(x, y, (0.104, 1.663), (0.052, 0.007)) * facing)
    color = mix(color, [0.36, 0.135, 0.10], 0.91 * spot(x, y, (MOUTH_HALF_WIDTH, MOUTH + 0.004),
                                                    (0.013, 0.0095)) * facing)
    color = mix(color, [0.98, 0.72, 0.57], 0.26 * spot(x, y, (0.008, 1.440), (0.046, 0.022)) * facing)
    color = mix(color, SHADE, 0.30 * spot(x, y, (0.040, 1.680), (0.014, 0.040)) * facing)
    color = mix(color, [0.96, 0.73, 0.60], 0.44 * spot(x, y, (0.0, 1.659), (0.014, 0.035)) * facing)
    color = mix(color, BROW, 0.965 * brow(x, y) * facing)
    color = mix(color, [0.37, 0.132, 0.098], 0.52 * spot(x, y, (0.064, 1.508), (0.009, 0.005)) * facing)
    # Take pigment from inside each lip, leaving the study's painted mouth
    # opening out of the texture. Only the contact loop defines the crease.
    upper_rose = PORTRAIT[335:345, :30, :3].mean(axis=(0, 1))
    lower_rose = PORTRAIT[363:374, :30, :3].mean(axis=(0, 1))
    rose = mix(lower_rose * [1.055, 0.845, 0.86], upper_rose * [0.935, 0.812, 0.851], lip_upper)
    # The margins turn into the corners and receive less bounce. Preserve
    # a softer transition across the centre of the lower lip.
    rose *= 1 - (0.13 * smoothstep(0.038, 0.065, x))[..., None]
    # Radial creases converge on the contact loop. Unequal flecks pick up
    # light on the lower lip without drawing a second, straight smile.
    bend = signed / (1 + 1.9 * (y - MOUTH))
    grain = np.sin(bend * 1290 + 1.62 * np.sin(bend * 619 + y * 23))
    grain *= smoothstep(0.060, 0.028, x) * smoothstep(0.05, 0.46, lip)
    rose *= 1 + (0.035 * grain)[..., None]
    gloss = spot(signed, y, (0.008, 1.493), (0.011, 0.0030))
    gloss += 0.66 * spot(signed, y, (-0.009, 1.492), (0.005, 0.0026))
    gloss += 0.42 * spot(signed, y, (0.024, 1.495), (0.004, 0.0022))
    rose = mix(rose, [1.0, 0.792, 0.71], gloss * (0.47 + 0.37 * grain) * (1 - lip_upper))
    rose = mix(rose, [0.32, 0.102, 0.082], 0.80 * smoothstep(0.65, 1, lip))
    color = mix(color, rose, smoothstep(-0.22, 0.34, lip))
    # Limit the nose and socket pigment to their local planes. Keep the
    # painted eye in the study away from both moving lid rims.
    socket = spot(x, y, (0.084, 1.690), (0.067, 0.042))
    nose = spot(x, y, (0.0, 1.608), (0.048, 0.047))
    tint = (1 - (1 - 0.64 * socket) * (1 - 0.81 * nose)) * smoothstep(1.549, 1.578, y)
    tint *= source[..., 3] * smoothstep(0.19, 0.29, z) * (1 - smoothstep(0.53, 0.94, lid))
    color = mix(color, source[..., :3], tint)
    lower_rim = smoothstep(0.73, 1.01, lid) * (1 - lid_upper) * smoothstep(0.048, 0.090, x)
    color = mix(color, [0.26, 0.108, 0.067], 0.75 * lower_rim)
    color = mix(color, [0.32, 0.14, 0.10], 0.64 * np.exp(-((lid - 0.89) / 0.125) ** 2) * (1 - lid_upper))
    # Warm under-eye half tone and the narrow reflected edge of the lid.
    color = mix(color, [0.45, 0.20, 0.15], 0.61 * spot(x, y, (0.107, 1.658), (0.062, 0.019)) * facing)
    waterline = np.exp(-((lid - 1.025) / 0.07) ** 2) * (1 - lid_upper)
    color = mix(color, [0.99, 0.71, 0.60], 0.55 * waterline)
    color = mix(color, [0.44, 0.205, 0.14], 0.48 * spot(x, y, (0.051, 1.707), (0.020, 0.029)) * facing)
    color = mix(color, [0.40, 0.159, 0.105], 0.32 * np.exp(-((lid - 0.6) / 0.090) ** 2) * lid_upper)
    # The upper lid catches a narrow strip of light below its fold.
    sheen = np.exp(-((lid - 0.783) / 0.062) ** 2) * lid_upper
    color = mix(color, [1.0, 0.75, 0.57], 0.62 * sheen * spot(x, y, (0.091, 1.721), (0.032, 0.018)))
    # Warm plane of the nose between its bridge and the cheeks.
    color = mix(color, [0.58, 0.275, 0.18], 0.35 * spot(x, y, (0.024, 1.619), (0.015, 0.043)) * facing)
    color = mix(color, [0.48, 0.175, 0.108], 0.36 * spot(x, y, (0.040, 1.591), (0.0047, 0.012)) * facing)
    # Define the transverse opening under each wing of the nose.
    nostril = spot(x, y - 0.16 * (x - 0.021), (0.021, 1.582), (0.0107, 0.0038))
    color = mix(color, [0.24, 0.059, 0.035], 0.87 * nostril * smoothstep(0.310, 0.342, z))
    color = mix(color, [1.0, 0.86, 0.77], 0.72 * spot(signed, y, (0.002, 1.606), (0.0058, 0.0041)) * facing)
    # Tapered lower lashes start just below the wet edge. Vary their
    # spacing along the arc and let the painted roots move with the lid.
    across, _, lower = eyelid_curves()
    below = EYE_OPENING[1] + np.interp(x - EYE_OPENING[0], across, lower) - y
    root = x - (below - 0.004) * (x - 0.087) * 13
    phase = root / 0.0065 + 0.16 * np.sin(root * 395)
    lash = np.exp(-(((phase + 0.5) % 1 - 0.5) / 0.18) ** 2)
    lash *= smoothstep(0.002, 0.005, below) * smoothstep(0.016 + 0.003 * np.sin(root * 270), 0.005, below)
    lash *= smoothstep(0.069, 0.101, root) * smoothstep(0.149, 0.136, root)
    color = mix(color, [0.145, 0.069, 0.044], 0.78 * lash * facing)
    # A softly occluded lower lid with a narrow edge facing the light.
    fold = smoothstep(0.075, 0.100, x) * smoothstep(0.152, 0.125, x)
    color = mix(color, [0.5, 0.27, 0.20], 0.29 * np.exp(-((below - 0.014) / 0.006) ** 2) * fold * facing)
    pores = cheek_detail(signed, y, z)
    color += pores * (1.55 * facing * (1 - smoothstep(0.0, 0.5, lid)))[..., None]
    # Under the hair the skin takes the color of the roots, and the neck its own paint.
    color = mix(color, ROOTS, 0.9 * scalp(position))
    return mix(color, neck_color, neck)


# Blender: fit the head to the saved neck and join it to the body.

def model_surface():
    body = bpy.data.objects["Sabrina_Surface"]
    if body.find_armature().get("asset_id") != "sabrina" or not bpy.data.filepath:
        raise RuntimeError("Open the maintained Sabrina source before rebuilding the head")
    return body


def neck_boundary(body):
    """Where the neck ends below the head: one record per position, in loop order."""
    mesh = body.data
    neck = [m.name for m in mesh.materials].index("Sabrina_Part_3")
    image = bpy.data.materials["Sabrina_Part_3"].node_tree.nodes["Image Texture"].image
    width, height = image.size
    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    pixels = pixels.reshape(height, width, 4)
    uv = mesh.uv_layers.active.data
    alpha = mesh.color_attributes["Color"].data
    normals = mesh.corner_normals
    corners, edges = {}, {}
    for polygon in mesh.polygons:
        if polygon.material_index != neck:
            continue
        keys = []
        for loop in polygon.loop_indices:
            vertex = mesh.loops[loop].vertex_index
            key = tuple(round(c, 6) for c in mesh.vertices[vertex].co)
            keys.append(key)
            u, v = uv[loop].uv
            texel = pixels[min(int(v * height), height - 1), min(int(u * width), width - 1), :3]
            corner = (vertex, np.array(normals[loop].vector), alpha[loop].color[3], texel)
            corners.setdefault(key, []).append(corner)
        for a, b in zip(keys, keys[1:] + keys[:1]):
            edges[frozenset((a, b))] = edges.get(frozenset((a, b)), 0) + 1
    links = {}
    for edge, count in edges.items():
        if count == 1 and len(edge) == 2:
            a, b = tuple(edge)
            links.setdefault(a, []).append(b)
            links.setdefault(b, []).append(a)
    start = max(links, key=lambda key: to_head(np.array(key))[1])
    loop, previous = [start], None
    while True:
        following = [key for key in links[loop[-1]] if key != previous]
        if not following or following[0] == start:
            break
        previous = loop[-1]
        loop.append(following[0])
    names = [group.name for group in body.vertex_groups]
    records = []
    for key in loop:
        found = corners[key]
        vertex = mesh.vertices[found[0][0]]
        normal = np.sum([c[1] for c in found], axis=0)
        records.append({
            "position": np.array(vertex.co),
            "weights": {names[g.group]: g.weight for g in vertex.groups if g.weight > 0},
            "normal": normal / np.linalg.norm(normal),
            "alpha": float(np.mean([c[2] for c in found])),
            "color": np.mean([c[3] for c in found], axis=0),
        })
    return records


def stitch(upper, lower, points):
    """Triangles between two closed loops of vertex indices that run the same way round."""
    start = int(np.linalg.norm(points[lower] - points[upper[0]], axis=1).argmin())
    lower = np.roll(lower, -start)
    triangles = []
    i = j = 0
    while i < len(upper) or j < len(lower):
        a, b = upper[i % len(upper)], lower[j % len(lower)]
        next_a, next_b = upper[(i + 1) % len(upper)], lower[(j + 1) % len(lower)]
        # Advance along whichever loop leaves the shorter diagonal.
        along_upper = np.linalg.norm(points[next_a] - points[b]) <= np.linalg.norm(points[next_b] - points[a])
        if j >= len(lower) or (i < len(upper) and along_upper):
            triangles.append((int(a), int(b), int(next_a)))
            i += 1
        else:
            triangles.append((int(a), int(b), int(next_b)))
            j += 1
    return triangles


def neck_blend(points, ring_points, reach=0.02):
    """Share of each neck loop vertex in each point's values, and the distance to the loop.

    Nearby loop vertices dominate, but several always contribute, so values that
    differ along the loop never meet at a hard border on the head.
    """
    gap = np.linalg.norm(points[:, None] - ring_points[None], axis=2)
    share = 1 / (gap ** 2 + reach ** 2) ** 2
    return share / share.sum(1, keepdims=True), gap.min(1)


def redness(rgb):
    """CIE a* of sRGB colors: skin paint is far redder than blonde hair paint."""
    linear = np.where(rgb > 0.04045, ((rgb + 0.055) / 1.055) ** 2.4, rgb / 12.92)
    xyz = linear @ np.array([[0.4124, 0.2126], [0.3576, 0.7152], [0.1805, 0.0722]]) / [0.9505, 1.0]
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return 500 * (f[..., 0] - f[..., 1])


def imported_face(mesh):
    """Skin and painted eyes of the imported face, leaving its strands of hair."""
    face = [m.name for m in mesh.materials].index("Sabrina_Face")
    image = bpy.data.images["Sabrina_Complexion"]
    width, height = image.size
    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    pixels = pixels.reshape(height, width, 4)
    uv = mesh.uv_layers.active.data
    place = to_head(np.array([v.co[:] for v in mesh.vertices]))
    distance = skin(place)
    buried, close = distance < 0.002, distance < 0.03
    samples = np.array([[1, 1, 1], [3, 1, 1], [1, 3, 1], [1, 1, 3]]) / [[3], [5], [5], [5]]
    owned = np.zeros(len(mesh.polygons), dtype=bool)
    for polygon in mesh.polygons:
        if polygon.material_index != face:
            continue
        at = samples @ np.array([uv[loop].uv[:] for loop in polygon.loop_indices])
        texels = pixels[np.clip((at[:, 1] * height).astype(int), 0, height - 1),
                        np.clip((at[:, 0] * width).astype(int), 0, width - 1), :3]
        corners = list(polygon.vertices)
        # Strands painted flat on the old forehead would leave ragged patches on the new one.
        flat = close[corners].all() and (np.abs(place[corners, 0]) < 0.2).all() and (place[corners, 2] > 0.2).all()
        owned[polygon.index] = np.median(redness(texels)) > 15.5 or buried[corners].all() or flat
    return owned


def remove_previous(body):
    """Delete the head built by an earlier run, or the imported face on the first run."""
    mesh = body.data
    details = [m.name for m in mesh.materials].index("Sabrina_Features")
    if OWNED in mesh.attributes:
        owned = np.zeros(len(mesh.polygons), dtype=bool)
        mesh.attributes[OWNED].data.foreach_get("value", owned)
    else:
        owned = imported_face(mesh)
    edit = bmesh.new()
    edit.from_mesh(mesh)
    edit.faces.ensure_lookup_table()
    replaced = [f for f in edit.faces if owned[f.index] or f.material_index == details]
    bmesh.ops.delete(edit, geom=replaced, context="FACES")
    bmesh.ops.delete(edit, geom=[v for v in edit.verts if not v.link_faces], context="VERTS")
    edit.to_mesh(mesh)
    edit.free()
    mesh.update()
    if OWNED not in mesh.attributes:
        mesh.attributes.new(OWNED, "BOOLEAN", "FACE")


def facial_planes(points):
    """Sculpt the planes of the cheek, jaw and lips, shared by every shape key."""
    x, y, z = points.T

    temple = smoothstep(0.032, 0.175, np.abs(x)) * smoothstep(0.15, 0.27, z)
    cheek = np.exp(-((y - 1.634) / 0.127) ** 2)
    # The underside rises from the chin pad to the soft tissue under the jaw.
    # Fade out before the sewn neck boundary and before the mouth.
    underside = smoothstep(0.151, 0.211, z) * smoothstep(0.302, 0.173, z)
    lift = 0.008 * underside * smoothstep(1.49, 1.404, y)
    lower = smoothstep(1.60, 1.48, y) * smoothstep(0.145, 0.211, z)
    # Carry the cheek into the plane beside the mouth and hollow under the lip.
    pillar = spot(np.abs(x), y, (0.080, 1.491), (0.042, 0.066))
    philtrum = spot(x, y, (0, 1.549), (0.009, 0.014))
    depth_offset = 0.006 * pillar * lower - 0.003 * philtrum * smoothstep(0.30, 0.34, z)
    # Apply the same smooth displacement to the movable features and skin.
    # Fade out before the stitched neck loop and at the sides of the skull.
    relief = sample_portrait(RELIEF, np.abs(x), y)
    # Blend back into the continuous cheek volume before reaching the
    # outer edge of the source depth field.
    central = np.exp(-((x / 0.116) ** 4 + ((y - 1.651) / 0.176) ** 4))
    depth_offset += relief * smoothstep(0.175, 0.30, z) * central * (1 - 0.63 * lower)
    taper = smoothstep(0.055, 0.15, np.abs(x)) * smoothstep(1.64, 1.48, y)
    width = 1 - 0.058 * lower - 0.055 * taper * smoothstep(0.145, 0.235, z)

    # Fit the outline of the levelled portrait. Narrow the sides at the
    # cheekbones, preserving the sockets, temples, ear roots and neck loop.
    side = smoothstep(0.083, 0.184, np.abs(x)) * smoothstep(0.038, 0.140, z)
    cheek_band = np.exp(-((y - 1.589) / 0.101) ** 2)
    width -= 0.102 * side * cheek_band * smoothstep(1.452, 1.511, y)

    # Carry the chin down from the fold under the lip, keeping the jaw
    # angle high at the back. Recess the corners over the dental arch.
    front = smoothstep(0.154, 0.270, z)
    chin = smoothstep(1.491, 1.422, y) * np.exp(-(x / 0.105) ** 2)
    lift -= 0.016 * front * chin
    corners = spot(np.abs(x), y, (0.057, 1.495), (0.043, 0.053))
    depth_offset -= front * (0.024 * corners + 0.003 * chin + 0.006 * spot(x, y, (0, 1.465), (0.047, 0.036)))
    depth_offset -= 0.003 * spot(x, y, (0, 1.503), (0.051, 0.016)) * front
    depth_offset -= 0.006 * spot(x, y, (0, 1.642), (0.023, 0.037)) * front
    # Shape the philtral columns above the upper lip.
    depth_offset += front * (0.004 * spot(np.abs(x), y, (0.012, 1.531), (0.022, 0.014))
                             - 0.006 * spot(x, y, (0, 1.555), (0.018, 0.011)))
    jaw_side = spot(np.abs(x), y, (0.103, 1.483), (0.055, 0.064))
    width += 0.073 * jaw_side * smoothstep(0.14, 0.225, z) * smoothstep(0.038, 0.099, np.abs(x))
    # Round the angle at the masseter and blend the cheekbone into the
    # cheek, away from the socket. Keep the centre of the chin soft.
    malar = spot(np.abs(x), y, (0.145, 1.575), (0.050, 0.052))
    depth_offset += 0.012 * malar * smoothstep(0.125, 0.238, z)
    lift -= 0.003 * spot(np.abs(x), y, (0.062, 1.441), (0.039, 0.040)) * front

    # Ease the dome above the brows into the hairline of the levelled
    # portrait. Keep the brow ridge and facial landmarks in place.
    vault = smoothstep(1.61, 1.765, y) * smoothstep(0.119, 0.215, np.abs(x))
    width -= 0.063 * vault * smoothstep(0.343, 0.159, z)
    lift -= 0.023 * smoothstep(1.815, 2.013, y)
    # The occiput slopes inward to the nape, below the parietal plane.
    occiput = smoothstep(-0.094, -0.212, z) * smoothstep(1.505, 1.655, y)
    depth_offset += 0.013 * occiput * smoothstep(1.84, 1.63, y)
    brow_plane = smoothstep(1.763, 1.876, y) * smoothstep(0.167, 0.323, z)
    depth_offset -= 0.011 * brow_plane
    # Round the wings of the nose into the cheek and soften the break
    # between tip and columella. The inner nostril edge remains recessed.
    tip = spot(x, y, (0, 1.603), (0.036, 0.023)) * smoothstep(0.344, 0.375, z)
    lift -= 0.001 * tip
    depth_offset += 0.001 * tip
    wing = spot(np.abs(x), y, (0.022, 1.582), (0.020, 0.018)) * smoothstep(0.305, 0.360, z)
    depth_offset += 0.005 * wing
    lift -= 0.003 * wing
    # Match the transverse sections of the levelled study. The lower
    # cheek stays round down to the corners, then tapers into the chin.
    lower_cheek = spot(np.abs(x), y, (0.139, 1.535), (0.046, 0.059))
    width += 0.067 * lower_cheek * smoothstep(0.128, 0.221, z)
    width -= 0.030 * spot(np.abs(x), y, (0.075, 1.442), (0.041, 0.029)) * front
    depth_offset -= 0.0025 * spot(np.abs(x), y, (0.079, 1.494), (0.035, 0.028)) * front
    # The face study is levelled at the eyes. Keep the internal proportions
    # together as the head is fitted to the shoulders. The weight reaches zero
    # along the entire neck boundary, including the higher part at the nape.
    fitted = np.c_[x * width, y + lift, z - 0.018 * temple * cheek + depth_offset]
    weight = np.maximum(smoothstep(1.496, 1.664, y), smoothstep(0.163, 0.259, z))
    return fitted + (fitted - PORTRAIT_PIVOT) * ((PORTRAIT_SCALE - 1.0) * weight[:, None])


def fair_skin(surface):
    """Reduce local ridges after fitting the portrait, without shrinking the skull.

    Average over quad edges only. Alternate a broad pass with a smaller reverse
    pass to retain the cheek and jaw volumes. Apply a single correction field
    to the basis, expressions and sculpt controls to preserve their offsets.
    """
    base = facial_planes(surface["points"])
    quads, tags, mirror = surface["quads"], surface["tags"], surface["mirror"]
    x, y, z = base.T
    x = np.abs(x)
    front = smoothstep(0.062, 0.161, z)
    jaw = smoothstep(1.575, 1.480, y) * smoothstep(0.068, 0.148, z)
    cheeks = smoothstep(0.054, 0.093, x) * smoothstep(1.681, 1.631, y)
    nose = spot(x, y, (0.029, 1.600), (0.025, 0.032)) * smoothstep(0.318, 0.372, z)
    amount = np.maximum(0.88 * jaw, front * (0.31 + 0.48 * cheeks))
    amount = np.maximum(amount, 0.84 * nose)
    amount *= smoothstep(1.987, 1.891, y)
    for ids in (tags["eye_rings"][1:], tags["lip_rings"][2:], tags["grid"][:, 0]):
        amount[ids] = amount[mirror[ids]] = 0
    # Socket, mouth and crown charts have independent winding until the
    # mesh is joined. Count every neighbouring position once in each direction.
    edges = np.c_[quads.ravel(), np.roll(quads, -1, axis=1).ravel()]
    a, b = np.unique(np.vstack((edges, edges[:, ::-1])), axis=0).T
    degree = np.bincount(a, minlength=len(base))[:, None]
    fitted = base.copy()
    for step in (0.62, -0.31, 0.62, -0.31, 0.62, -0.31, 0.55):
        total = np.zeros_like(base)
        np.add.at(total, a, fitted[b])
        fitted += step * amount[:, None] * (total / degree - fitted)
    delta = fitted - base
    return 0.5 * (delta + mirrored(delta[mirror]))


def sculpt_controls(head, points, count, tags, mirror, ring_count, offsets, detail_offsets):
    """Editable bilateral form keys. Skin, lashes and mouth share contact points."""
    x, y, z = np.abs(points[:, 0]), points[:, 1], points[:, 2]
    front = smoothstep(0.19, 0.28, z)
    skin = np.arange(len(points)) < count
    safe = np.ones(len(points))
    safe[count:count + ring_count] = 0
    boundary = tags["grid"][:, 0]
    safe[np.r_[boundary, mirror[boundary]]] = 0
    zero = np.zeros(len(points))

    def control(name, dx=zero, dy=zero, dz=zero):
        moved = points + safe[:, None] * np.c_[dx, dy, dz]
        key = head.shape_key_add(name="Sculpt / " + name, from_mix=False)
        key.slider_min, key.slider_max = -1, 1
        key.data.foreach_set("co", to_model(facial_planes(moved)).ravel())

    chin = spot(x, y, (0, 1.435), (0.078, 0.041)) * front * skin * smoothstep(1.48, 1.45, y)
    control("Chin depth", dz=0.013 * chin)
    control("Chin length", dy=-0.010 * chin)
    jaw = spot(x, y, (0.112, 1.485), (0.071, 0.057)) * smoothstep(0.075, 0.18, z) * skin
    control("Jaw width", dx=0.012 * np.sign(points[:, 0]) * jaw * smoothstep(0.064, 0.103, x))
    cheek = spot(x, y, (0.128, 1.60), (0.070, 0.048)) * front * skin * smoothstep(1.66, 1.625, y)
    control("Cheek fullness", dz=0.010 * cheek)
    nose = spot(x, y, (0, 1.607), (0.041, 0.046)) * smoothstep(0.34, 0.38, z) * skin
    control("Nose projection", dz=0.009 * nose)
    control("Nose tip lift", dy=0.007 * nose)
    control("Nose width", dx=0.16 * points[:, 0] * nose)
    for upper, label in ((True, "Upper lip"), (False, "Lower lip")):
        mask = zero.copy()
        ids = tags["lip_rings"][2:5, tags["lip_upper"] == upper]
        bulge = np.array([0.11, 0.82, 1.0])[:, None] * (1 - (x[ids] / MOUTH_HALF_WIDTH).clip(0, 1)**2)
        mask[ids] = mask[mirror[ids]] = bulge
        control(label, dy=(0.003 if upper else -0.003) * mask, dz=0.005 * mask)

    # Move the smile corners and mouth lining together without changing the jaw.
    smile = np.r_[offsets["SoftSmile"], np.zeros((ring_count, 3)), detail_offsets["SoftSmile"]]
    amount = smoothstep(1.576, 1.54, y) * 0.32
    control("Mouth corners", *(smile * amount[:, None]).T)
    # The lid folds can change depth while the edges stay seated on the eyeball.
    for upper, label in ((True, "Upper lid fold"), (False, "Lower lid fold")):
        mask = zero.copy()
        ids = tags["eye_rings"][2, tags["eye_upper"] == upper]
        mask[ids] = mask[mirror[ids]] = np.sin(np.linspace(0, np.pi, len(ids)))
        control(label, dz=0.003 * mask)
    brow = spot(x, y, (0.103, 1.763), (0.10, 0.038)) * smoothstep(1.73, 1.755, y) * front * skin
    control("Brow height", dy=0.008 * brow)
    ear = (np.arange(len(points)) >= count + ring_count) * smoothstep(0.216, 0.28, x)
    control("Ear tips", dx=0.029 * np.sign(points[:, 0]) * ear, dy=0.039 * ear, dz=-0.018 * ear)


def build_head(body):
    ring = neck_boundary(body)
    ring_points = to_head(np.array([r["position"] for r in ring]))
    surface = build_surface(ring_points)
    points, quads, tags = surface["points"], surface["quads"], surface["tags"]
    count = len(points)
    details = features(surface)
    offsets = expressions(surface)
    detail_offsets = feature_offsets(surface, offsets)

    # Join the lowest row to the neck with a band of triangles.
    row = np.r_[tags["grid"][:, 0], surface["mirror"][tags["grid"][-2:0:-1, 0]]]
    turn = np.unwrap(np.arctan2(ring_points[:, 0], ring_points[:, 2] - NECK_AXIS))
    lower = count + np.arange(len(ring))
    if turn[-1] < turn[0]:
        lower = lower[::-1]
    band = stitch(row, lower, np.r_[points, ring_points])

    # Skin weights and the fill-light mask fade into the values saved on the neck.
    share, seam_distance = neck_blend(points, ring_points)
    ring_alpha = np.array([r["alpha"] for r in ring])
    alpha = 1 - scalp(points, margin=0.05)
    # Keep the underside of the jaw and the lip crease in partial shade
    # under the game shader's camera-facing fill.
    normal = gradient(points)
    under = smoothstep(1.55, 1.45, points[:, 1]) * smoothstep(-0.12, -0.75, normal[:, 1])
    crease = spot(np.abs(points[:, 0]), points[:, 1], (0, 1.47), (0.057, 0.013))
    alpha *= 1 - 0.40 * under - 0.24 * crease
    for lid_loop in (tags["eye_rings"], surface["mirror"][tags["eye_rings"]]):
        alpha[lid_loop[2:]] *= np.array([0.84, 0.64, 0.50])[:, None]
    for lip_loop in (tags["lip_rings"], surface["mirror"][tags["lip_rings"]]):
        alpha[lip_loop[2:]] = np.array([0.89, 0.80, 0.86, 0.51])[:, None]
    alpha = alpha + (share @ ring_alpha - alpha) * smoothstep(0.07, 0.01, seam_distance)
    names = sorted({name for r in ring for name in r["weights"]} | {"Head"})
    weights = np.zeros((count + len(ring), len(names)))
    for i, record in enumerate(ring):
        for name, weight in record["weights"].items():
            weights[count + i, names.index(name)] = weight
    blend = smoothstep(0.085, 0.0, seam_distance)[:, None]
    weights[:count] = blend * (share @ weights[count:])
    weights[:count, names.index("Head")] += 1 - blend[:, 0]
    # The game skins with four joints per vertex; keep the strongest and drop traces.
    own = weights[:count]
    own[own < np.sort(own, axis=1)[:, [-min(4, len(names))]]] = 0
    own[own < 0.002] = 0
    own /= own.sum(1, keepdims=True)

    all_points = np.r_[points, ring_points, details["points"]]
    faces = [tuple(int(v) for v in quad) for quad in quads] + band
    skin_faces = len(faces)
    faces += [tuple(v + count + len(ring) for v in face) for face in details["faces"]]

    mesh = bpy.data.meshes.new("Sabrina_Head")
    mesh.from_pydata(to_model(facial_planes(all_points)).tolist(), [], faces)
    mesh.materials.append(bpy.data.materials["Sabrina_Face"])
    mesh.materials.append(bpy.data.materials["Sabrina_Features"])
    material = np.zeros(len(faces), dtype=np.int32)
    material[skin_faces:] = 1
    mesh.polygons.foreach_set("material_index", material)
    mesh.polygons.foreach_set("use_smooth", np.ones(len(faces), dtype=bool))
    mesh.update()

    # Face outward: the skin away from its own volume, the details away from the eyes.
    outward = np.r_[gradient(points), gradient(ring_points), details["outward"]]
    edit = bmesh.new()
    edit.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(edit, faces=edit.faces)
    seen = set()
    for face in edit.faces:
        if face in seen:
            continue
        island, pending = [], [face]
        seen.add(face)
        while pending:
            current = pending.pop()
            island.append(current)
            for edge in current.edges:
                for other in edge.link_faces:
                    if other not in seen:
                        seen.add(other)
                        pending.append(other)
        facing = sum(float(to_head(np.array(f.normal)) @ outward[[v.index for v in f.verts]].mean(0)) for f in island)
        if facing < 0:
            bmesh.ops.reverse_faces(edit, faces=island)
    edit.to_mesh(mesh)
    edit.free()

    loops = np.empty(len(mesh.loops), dtype=np.int32)
    mesh.loops.foreach_get("vertex_index", loops)
    loop_face = np.repeat(np.arange(len(faces)), [p.loop_total for p in mesh.polygons])

    # UVs: the skin unwraps into the atlas; faces at the back of the head share one texel.
    uv, hidden = unwrap(points)
    uv = np.r_[uv, unwrap(ring_points)[0], np.tile(HIDDEN_UV, (len(details["points"]), 1))]
    hidden = np.r_[hidden, unwrap(ring_points)[1], np.ones(len(details["points"]), dtype=bool)]
    hidden_face = np.array([any(hidden[v] for v in face) for face in faces])
    corner_uv = uv[loops]
    corner_uv[hidden_face[loop_face]] = HIDDEN_UV
    mesh.uv_layers.new(name="UVMap").data.foreach_set("uv", corner_uv.ravel())

    colors = np.ones((len(all_points), 4))
    colors[:count, 3] = alpha
    # A slightly warmer tint also identifies the moist lip and lid rims
    # to the game shader. The mask follows all four facial expressions.
    for field in (tags["lip_rings"], surface["mirror"][tags["lip_rings"]]):
        colors[field[2:], 2] = np.array([1.0, 0.93, 0.88, 0.95])[:, None]
    for field in (tags["eye_rings"], surface["mirror"][tags["eye_rings"]]):
        colors[field[3:], 2] = np.array([0.95, 0.90])[:, None]
    colors[count:count + len(ring), 3] = ring_alpha
    colors[count + len(ring):, :3] = details["colors"]
    colors[count + len(ring):, 3] = details["fill"]
    layer = mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
    layer.data.foreach_set("color", colors[loops].astype(np.float32).ravel())
    mesh.attributes.new(OWNED, "BOOLEAN", "FACE").data.foreach_set("value", np.ones(len(faces), dtype=bool))

    # The band's lower corners take the neck's normals, so light crosses the seam evenly.
    custom = np.zeros((len(loops), 3))
    on_ring = (loops >= count) & (loops < count + len(ring))
    custom[on_ring] = np.array([r["normal"] for r in ring])[loops[on_ring] - count]
    mesh.normals_split_custom_set(custom.tolist())

    head = bpy.data.objects.new("Sabrina_Head", mesh)
    bpy.context.scene.collection.objects.link(head)
    head.matrix_world = body.matrix_world
    for column, name in enumerate(names):
        group = head.vertex_groups.new(name=name)
        for index in np.flatnonzero(weights[:, column] > 0):
            group.add([int(index)], float(weights[index, column]), "REPLACE")
    head.vertex_groups["Head"].add(list(range(count + len(ring), len(all_points))), 1.0, "REPLACE")
    head.shape_key_add(name="Basis")
    for name in EXPRESSIONS:
        moved = all_points.copy()
        moved[:count] += offsets[name]
        moved[count + len(ring):] += detail_offsets[name]
        head.shape_key_add(name=name).data.foreach_set("co", to_model(facial_planes(moved)).ravel())

    sculpt_controls(head, all_points, count, tags, surface["mirror"], len(ring), offsets, detail_offsets)
    correction = to_model(fair_skin(surface)).astype(np.float32)
    coords = np.empty((len(all_points), 3), dtype=np.float32)
    for key in mesh.shape_keys.key_blocks:
        key.data.foreach_get("co", coords.ravel())
        coords[:count] += correction
        key.data.foreach_set("co", coords.ravel())
    mesh.shape_keys.key_blocks[0].data.foreach_get("co", coords.ravel())
    mesh.vertices.foreach_set("co", coords.ravel())
    mesh.update()
    body["portrait_scale"] = PORTRAIT_SCALE
    body["portrait_pivot"] = PORTRAIT_PIVOT
    paint_complexion(surface, band, uv[:count + len(ring)], hidden_face[:skin_faces], ring, seam_distance, share)
    return head


def paint_complexion(surface, band, uv, hidden, ring, seam_distance, share):
    """Paint the head's square of the complexion image from the skin and its join to the neck."""
    points, quads, tags = surface["points"], surface["quads"], surface["tags"]
    count, partner = len(points), surface["mirror"]
    lip = np.full(count, -1.0)
    lip_upper = np.zeros(count)
    for ring_index, value in enumerate((-1.0, -0.45, 0.0, 0.56, 0.69, 1.0)):
        lip[tags["lip_rings"][ring_index]] = value
        lip_upper[tags["lip_rings"][ring_index]] = tags["lip_upper"]
    lid = np.zeros(count)
    lid_upper = np.zeros(count)
    for ring_index, value in enumerate((0.0, 0.38, 0.70, 1.0, 1.2)):
        lid[tags["eye_rings"][ring_index]] = value
        lid_upper[tags["eye_rings"][ring_index]] = tags["eye_upper"]
    # The dark lash line fades out before it reaches the inner corner.
    liner = np.zeros(count)
    upper = np.flatnonzero(tags["eye_upper"])
    liner[tags["eye_rings"][:, upper]] = smoothstep(1.0, 0.78, np.linspace(0, 1, len(upper)))
    for field in (lip, lip_upper, lid, lid_upper, liner):
        field[partner[:surface["half"]]] = field[:surface["half"]]
    neck = smoothstep(0.158, 0.004, seam_distance) ** 1.25
    ring_color = np.array([r["color"] for r in ring])
    values = np.c_[points, lip, lip_upper, lid, lid_upper, liner, neck, share @ ring_color]
    # The loop itself carries the neck's own paint, texel for texel.
    joined = np.zeros((len(ring), values.shape[1]))
    joined[:, :3] = to_head(np.array([r["position"] for r in ring]))
    joined[:, 3] = -1
    joined[:, 8] = 1
    joined[:, 9:] = [r["color"] for r in ring]
    values = np.r_[values, joined]

    image = bpy.data.images["Sabrina_Complexion"]
    width, height = image.size
    size = int(round(ATLAS[2] * width))
    left, bottom = int(round(ATLAS[0] * width)), int(round(ATLAS[1] * height))
    visible = quads[~hidden[:len(quads)]]
    seam_triangles = np.array(band)[~hidden[len(quads):]]
    triangles = np.r_[visible[:, [0, 1, 2]], visible[:, [0, 2, 3]], seam_triangles]
    fields, covered = rasterize(uv, triangles, values, size)
    fields, covered = spread(fields, covered)
    fields[~covered] = 0
    fields[~covered, :3] = (0, 2.0, -0.2)  # A point on the scalp, for the texel hidden faces share.
    color = paint(fields[..., :3], *(fields[..., i] for i in range(3, 9)), fields[..., 9:12])

    pixels = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    pixels = pixels.reshape(height, width, 4)
    pixels[bottom:bottom + size, left:left + size, :3] = np.clip(color, 0, 1)
    pixels[bottom:bottom + size, left:left + size, 3] = 1
    image.pixels.foreach_set(pixels.ravel())
    image.update()
    image.pack()


def check_atlas(body):
    """The head's square must not hold paint for any polygon kept from before."""
    mesh = body.data
    face = [m.name for m in mesh.materials].index("Sabrina_Face")
    uv = mesh.uv_layers.active.data
    low, high = np.array(ATLAS[:2]), np.array(ATLAS[:2]) + ATLAS[2]
    for polygon in mesh.polygons:
        if polygon.material_index != face:
            continue
        corners = np.array([uv[loop].uv[:] for loop in polygon.loop_indices])
        if (corners.max(0) > low).all() and (corners.min(0) < high).all():
            raise RuntimeError("Hairline paint overlaps the head's part of the complexion image")


def main():
    body = model_surface()
    for key in list(body.data.shape_keys.key_blocks)[::-1]:
        if key.name.startswith("Sculpt / "):
            body.shape_key_remove(key)
    remove_previous(body)
    check_atlas(body)
    face = bpy.data.materials["Sabrina_Face"].node_tree.nodes["Principled BSDF"]
    skin_shader = bpy.data.materials["Sabrina_Part_3"].node_tree.nodes["Principled BSDF"]
    for channel in ("Roughness", "Specular IOR Level"):
        face.inputs[channel].default_value = skin_shader.inputs[channel].default_value
    head = build_head(body)
    bpy.ops.object.select_all(action="DESELECT")
    head.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.join()
    keys = body.data.shape_keys.key_blocks
    if [key.name for key in keys if not key.name.startswith("Sculpt / ")] != ["Basis", *EXPRESSIONS]:
        raise RuntimeError("Facial shape keys changed order")
    for key in keys:
        key.value = 0
    body.active_shape_key_index = 0
    body.data.update()
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)
    print("REBUILT SABRINA HEAD", len(body.data.polygons), "polygons")


if __name__ == "__main__":
    main()
