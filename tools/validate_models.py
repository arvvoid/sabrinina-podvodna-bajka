#!/usr/bin/env python3
# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Validate shipped rigged glTF assets without requiring Blender or Godot."""

import json
import math
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXPECTED = {
    "sabrina": (
        {
            "Idle",
            "Swim",
            "Sing",
            "Wave",
            "Throw",
            "Hurt",
            "Turn_Left",
            "Turn_Right",
            "Dive",
            "Greeting",
        },
        {
            "Root",
            "Head",
            "Tail_1",
            "Tail_4",
            "Hand_L",
            "Hand_R",
            "Clavicle_L",
            "Clavicle_R",
        },
    ),
    "jellyfish": (
        {"Pulse", "Nibble", "Drift"},
        {"Root", "Bell", "Mouth", "Tentacle_0_0", "Tentacle_7_2"},
    ),
    **{
        n: ({"Idle", "Swim"}, {"Root", "Spine", "Peduncle", "Caudal", "Fin_L", "Fin_R"})
        for n in [
            "clownfish",
            "blue_tang",
            "butterflyfish",
            "bannerfish",
            "parrotfish",
            "blue_wrasse",
            "fire_goby",
            "royal_tang",
            "yellow_tang",
            "emperor_angelfish",
            "coral_anthias",
            "cardinalfish",
        ]
    },
}
FORMATS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
BRAID = tuple(f"Hair_0_{i}" for i in range(1, 11))


def read_glb(path):
    raw = path.read_bytes()
    magic, version, length = struct.unpack_from("<III", raw)
    assert (
        magic == 0x46546C67 and version == 2 and length == len(raw)
    ), f"{path}: invalid GLB header"
    offset = 12
    document = None
    binary = None
    while offset < len(raw):
        n, kind = struct.unpack_from("<II", raw, offset)
        chunk = raw[offset + 8 : offset + 8 + n]
        offset += 8 + n
        if kind == 0x4E4F534A:
            document = json.loads(chunk)
        elif kind == 0x004E4942:
            binary = chunk
    assert document is not None and binary is not None
    return document, binary


def values(document, binary, index):
    accessor = document["accessors"][index]
    width = WIDTHS[accessor["type"]]

    def read(view_index, offset, count, component, columns):
        view = document["bufferViews"][view_index]
        fmt = "<" + FORMATS[component] * columns
        size = struct.calcsize(fmt)
        stride = view.get("byteStride", size)
        assert offset + (count - 1) * stride + size <= view["byteLength"]
        offset += view.get("byteOffset", 0)
        assert offset + (count - 1) * stride + size <= len(binary)
        return [struct.unpack_from(fmt, binary, offset + i * stride) for i in range(count)]

    decoded = (
        read(
            accessor["bufferView"],
            accessor.get("byteOffset", 0),
            accessor["count"],
            accessor["componentType"],
            width,
        )
        if "bufferView" in accessor
        else [(0,) * width for _ in range(accessor["count"])]
    )
    if "sparse" in accessor:
        sparse = accessor["sparse"]
        indices, data = sparse["indices"], sparse["values"]
        rows = read(
            indices["bufferView"],
            indices.get("byteOffset", 0),
            sparse["count"],
            indices["componentType"],
            1,
        )
        updates = read(
            data["bufferView"],
            data.get("byteOffset", 0),
            sparse["count"],
            accessor["componentType"],
            width,
        )
        assert all(0 <= row[0] < len(decoded) for row in rows)
        assert all(rows[i][0] < rows[i + 1][0] for i in range(len(rows) - 1))
        for (row,), update in zip(rows, updates):
            decoded[row] = update
    if accessor.get("normalized"):
        divisor = {5121: 255, 5123: 65535}[accessor["componentType"]]
        decoded = [tuple(x / divisor for x in row) for row in decoded]
    assert all(math.isfinite(x) for row in decoded for x in row)
    return decoded


def image_size(document, binary, image):
    view = document["bufferViews"][image["bufferView"]]
    payload = binary[
        view.get("byteOffset", 0) : view.get("byteOffset", 0) + view["byteLength"]
    ]
    if payload.startswith(b"\x89PNG"):
        return struct.unpack_from(">II", payload, 16)
    assert payload.startswith(b"\xff\xd8"), "Expected embedded PNG or JPEG"
    offset = 2
    while offset < len(payload):
        assert payload[offset] == 255
        marker = payload[offset + 1]
        offset += 2
        if marker in (216, 217):
            continue
        size = struct.unpack_from(">H", payload, offset)[0]
        if marker in (192, 193, 194):
            height, width = struct.unpack_from(">HH", payload, offset + 3)
            return width, height
        offset += size
    raise AssertionError("Missing JPEG dimensions")


def validate_reef():
    assert (ROOT / "art/environments/reef_ruins.blend").is_file(), "Editable reef source missing"
    path = ROOT / "assets/environments/reef_ruins.glb"
    document, binary = read_glb(path)
    assert not document.get("skins") and not document.get(
        "animations"
    ), "Scenery must not contain frozen character rigs"
    triangles = 0
    vertices = []
    for mesh in document["meshes"]:
        for primitive in mesh["primitives"]:
            attrs = primitive["attributes"]
            assert {"POSITION", "NORMAL", "TEXCOORD_0"} <= set(attrs)
            positions = values(document, binary, attrs["POSITION"])
            assert all(p[2] >= 4.5 for p in positions) or all(
                p[2] <= -3.9 for p in positions
            ), "Reef surface crosses the actor depth band"
            vertices.extend(positions)
            triangles += len(values(document, binary, primitive["indices"])) // 3
    assert 0 < triangles <= 160000, "Reef triangle budget exceeded"
    front = [p for p in vertices if p[2] > 1]
    assert front, "Near reef must occlude the lower-left swimming plane"
    assert all(
        p[0] < -7.5 and p[1] < 5.5 for p in front
    ), "Foreground must leave the main play area clear"
    assert max(p[2] for p in vertices) < 6, "Foreground cannot approach the camera"
    assert min(p[2] for p in vertices) < -20, "Reef needs a distant layer"
    assert all("uri" not in i and max(image_size(document, binary, i)) <= 2048 for i in document["images"])
    assert document["materials"][0]["pbrMetallicRoughness"].get("baseColorTexture")
    assert document["materials"][0].get("normalTexture")
    print(f"reef_ruins: {triangles} triangles; embedded 2K maps and stage bounds OK")


def validate_crystal():
    assert (ROOT / "art/props/ocean_crystal.blend").is_file(), "Editable crystal source missing"
    path = ROOT / "assets/props/ocean_crystal.glb"
    document, binary = read_glb(path)
    triangles = 0
    assert len(document["meshes"]) == 1 and len(document["materials"]) == 1
    for primitive in document["meshes"][0]["primitives"]:
        assert {"POSITION", "NORMAL", "TEXCOORD_0"} <= set(primitive["attributes"])
        points = values(document, binary, primitive["attributes"]["POSITION"])
        assert 1.34 < max(p[1] for p in points) - min(p[1] for p in points) < 1.36
        triangles += len(values(document, binary, primitive["indices"])) // 3
    assert 0 < triangles <= 3100, "Crystal must remain within its small-screen budget"
    assert all("uri" not in i and max(image_size(document, binary, i)) <= 1024 for i in document["images"])
    assert document["materials"][0]["pbrMetallicRoughness"].get("baseColorTexture")
    assert document["materials"][0].get("normalTexture")
    print(f"ocean_crystal: {triangles} triangles; centered scale, embedded 1K maps OK")


def validate_groom(document, binary, mesh):
    """The opaque braid and the cutout strands share a single skin and no morphs."""
    primitives = mesh["primitives"]
    assert len(primitives) == 2, "Expected one sculpted hair surface and one set of hair cards"
    joints = [document["nodes"][j]["name"] for j in document["skins"][0]["joints"]]
    allowed = {"Head", *BRAID}
    triangles = 0
    for primitive in primitives:
        material = document["materials"][primitive["material"]]
        name = material["name"]
        assert not primitive.get("targets"), "Hair must not duplicate facial morph targets"
        count = document["accessors"][primitive["indices"]]["count"]
        assert count > 0 and count % 3 == 0, f"{name}: missing hair triangles"
        triangles += count // 3
        attributes = primitive["attributes"]
        assert "TANGENT" in attributes, "Anisotropic lighting requires exported tangents"
        tangents = values(document, binary, attributes["TANGENT"])
        assert all(
            abs(sum(x * x for x in tangent[:3]) - 1) < 0.001
            and abs(abs(tangent[3]) - 1) < 0.001
            for tangent in tangents
        ), f"{name}: invalid hair tangent basis"
        weights = values(document, binary, attributes["WEIGHTS_0"])
        indices = values(document, binary, attributes["JOINTS_0"])
        assert len(tangents) == len(weights), f"{name}: missing vertex tangents"
        influences = [
            {joints[i]: w for i, w in zip(row_indices, row_weights) if w > 0.0001}
            for row_indices, row_weights in zip(indices, weights)
        ]
        assert all(row.keys() <= allowed for row in influences), (
            f"{name}: hair must not inherit arm, torso or tail weights"
        )
        texture = material["pbrMetallicRoughness"]["baseColorTexture"]["index"]
        image = document["images"][document["textures"][texture]["source"]]
        if name == "Sabrina_Wisps":
            assert material.get("alphaMode") == "MASK" and material.get("doubleSided"), (
                "Hair cards need two-sided alpha masking"
            )
            assert 0 < material.get("alphaCutoff", 0.5) < 1
            view = document["bufferViews"][image["bufferView"]]
            # PNG IHDR color types 4 and 6 carry grayscale+alpha and RGBA.
            assert image["mimeType"] == "image/png" and binary[view.get("byteOffset", 0) + 25] in (4, 6), (
                "Hair cards need a texture with an alpha channel"
            )
            continue
        assert material.get("alphaMode", "OPAQUE") == "OPAQUE"
        assert material.get("normalTexture"), "Missing baked hair detail"
        assert image_size(document, binary, image) == (2048, 2048), "Expected a 2K hair atlas"
        assert sum(row.get("Head", 0) > 0.999 for row in influences) > 100, (
            "Scalp and face-adjacent roots must stay pinned to Head"
        )
        for bone in BRAID:
            assert any(row.get(bone, 0) > 0.01 for row in influences), f"Unweighted braid link {bone}"
    assert triangles < 25000, "Hair triangle budget exceeded"
    assert all(
        not document["nodes"][channel["target"]["node"]]["name"].startswith("Hair_")
        for animation in document["animations"]
        for channel in animation["channels"]
    ), "Runtime braid movement must not compete with baked hair animation tracks"
    print(
        f"Sabrina: {triangles} hair triangles, masked wisps, "
        f"{len(BRAID)} weighted braid links and pinned scalp OK"
    )


def main():
    for name, (clips, bones) in EXPECTED.items():
        path = ROOT / f"assets/models/{name}.glb"
        document, binary = read_glb(path)
        assert (
            ROOT / f"art/characters/{name}.blend"
        ).is_file(), f"{name}: editable source missing"
        assert len(document.get("skins", [])) == 1, f"{name}: needs exactly one skin"
        skin = document["skins"][0]
        joints = skin["joints"]
        names = {document["nodes"][j]["name"] for j in joints}
        assert bones <= names, f"{name}: missing joints {bones-names}"
        assert len(joints) <= (96 if name == "sabrina" else 64), f"{name}: bone budget exceeded"
        if name == "sabrina":
            assert all(image.get("mimeType") in {"image/png", "image/jpeg"} for image in document["images"]), (
                "Character textures must use the game's supported PNG/JPEG formats"
            )
            by_name = {document["nodes"][j]["name"]: j for j in joints}
            assert not any(
                token in joint.lower()
                for joint in names
                for token in ("thigh", "calf", "knee", "foot", "toe", "ankle")
            ), "Mermaid must not retain humanoid leg joints"
            required = {f"Tail_{i}" for i in range(1, 7)}
            assert {n for n in names if n.startswith("Hair_")} == set(BRAID), (
                "Expected one ten-joint braid"
            )
            required.update(BRAID)
            required |= {
                f"{finger}_{side}_{segment}"
                for finger in ("Thumb", "Index", "Mid", "Ring", "Pinky")
                for side in ("L", "R") for segment in range(1, 4)
            }
            required |= {
                f"{fin}_{side}_{segment}"
                for fin in ("HipFin", "LowerFin")
                for side in ("L", "R") for segment in (1, 2)
            }
            required |= {f"{fin}_{side}" for fin in ("Fluke", "FlukeTip") for side in ("L", "R")}
            required |= {f"Elbow_{side}" for side in ("L", "R")}
            assert required <= names, f"Mermaid missing anatomical joints: {required - names}"
            tail = [f"Tail_{i}" for i in range(1, 7)]
            for chain in (tail, ("Head", *BRAID)):
                for parent, child in zip(chain, chain[1:]):
                    assert by_name[child] in document["nodes"][by_name[parent]].get("children", []), (
                        f"{child} must inherit {parent}"
                    )
            for side in ("L", "R"):
                shoulder = document["nodes"][by_name["Clavicle_" + side]]
                assert by_name["UpperArm_" + side] in shoulder.get(
                    "children", []
                ), "Arm must inherit its collarbone"
                upper = document["nodes"][by_name["UpperArm_" + side]]
                assert {
                    by_name["Forearm_" + side], by_name["Elbow_" + side], by_name["Shoulder_" + side]
                } <= set(upper.get("children", [])), "Arm supports must not change the forearm chain"

        assert len(values(document, binary, skin["inverseBindMatrices"])) == len(joints)
        animations = {attributes["name"]: attributes for attributes in document["animations"]}
        assert clips <= set(animations), f"{name}: missing animation clips"
        for clip in clips:
            animation = animations[clip]
            assert animation["channels"], f"{name}/{clip}: empty animation"
            animated = False
            stroke = 0.0
            for channel in animation["channels"]:
                assert channel["target"]["node"] in joints
                sampler = animation["samplers"][channel["sampler"]]
                times = values(document, binary, sampler["input"])
                poses = values(document, binary, sampler["output"])
                assert times == sorted(times) and len(times) == len(poses)
                if channel["target"]["path"] == "rotation":
                    dot = abs(sum(x * y for x, y in zip(poses[0], poses[-1])))
                    assert dot > 0.9999, f"{name}/{clip}: rotation jumps at loop seam"
                    bone_name = document["nodes"][channel["target"]["node"]]["name"]
                    if name == "sabrina":
                        for index in range(1, len(poses)):
                            gap = times[index][0] - times[index - 1][0]
                            alignment = min(
                                1,
                                abs(
                                    sum(
                                        x * y
                                        for x, y in zip(poses[index - 1], poses[index])
                                    )
                                ),
                            )
                            assert 2 * math.acos(alignment) <= max(
                                0.12, gap * 22
                            ), f"{name}/{clip}/{bone_name}: abrupt joint flip"

                    if bone_name == ("Tail_4" if name == "sabrina" else "Caudal"):
                        stroke = max(
                            2
                            * math.acos(
                                min(1, abs(sum(x * y for x, y in zip(poses[0], pose))))
                            )
                            for pose in poses
                        )
                if len(poses) > 1 and poses[0] != poses[len(poses) // 3]:
                    animated = True
            assert animated, f"{name}/{clip}: no animated joint motion"
            if name != "jellyfish" and clip in {"Idle", "Swim"}:
                assert stroke > 0.15, f"{name}/{clip}: tail motion is too small to read"
        if name != "jellyfish":
            texture_limit = 2048 if name == "sabrina" else 512
            assert all(
                max(image_size(document, binary, i)) <= texture_limit for i in document["images"]
            ), f"{name}: texture budget exceeded"
        triangles = 0
        weighted_joints = set()
        for mesh in document["meshes"]:
            for primitive in mesh["primitives"]:
                attributes = primitive["attributes"]
                assert {
                    "POSITION",
                    "NORMAL",
                    "TEXCOORD_0",
                    "COLOR_0",
                    "JOINTS_0",
                    "WEIGHTS_0",
                } <= set(attributes)
                pos = values(document, binary, attributes["POSITION"])
                weights = values(document, binary, attributes["WEIGHTS_0"])
                indices = values(document, binary, attributes["JOINTS_0"])
                assert len(pos) == len(weights) == len(indices)
                assert all(
                    abs(sum(w) - 1) < 0.0002 and min(w) >= 0 for w in weights
                ), f"{name}: invalid skin weights"
                assert all(
                    0 <= j < len(joints) for row in indices for j in row
                ), f"{name}: joint index outside skin"
                weighted_joints.update(
                    document["nodes"][joints[index]]["name"]
                    for row_weights, row_indices in zip(weights, indices)
                    for weight, index in zip(row_weights, row_indices) if weight > 0.01
                )
                triangles += len(values(document, binary, primitive["indices"])) // 3
        budget = 78000 if name == "sabrina" else 12000 if name == "jellyfish" else 8000
        assert triangles <= budget, f"{name}: triangle budget exceeded ({triangles})"
        if name == "sabrina":
            assert required <= weighted_joints, (
                f"Mermaid anatomical joints without meaningful skin weights: {required - weighted_joints}"
            )
        assert all(
            "uri" not in image for image in document.get("images", [])
        ), f"{name}: textures must be embedded"
        print(
            f"{name}: {triangles} triangles, {len(joints)} bones, {len(clips)} animated clips; skin and textures OK"
        )
    document, binary = read_glb(ROOT / "assets/models/sabrina.glb")
    hair_meshes = []
    facial_meshes = []
    for mesh in document["meshes"]:
        names = {
            document["materials"][p["material"]]["name"] for p in mesh["primitives"]
        }
        if names == {"Sabrina_Hair", "Sabrina_Wisps"}:
            hair_meshes.append(mesh)
            continue
        facial_meshes.append(mesh)
        expressions = ["Blink", "SoftSmile", "Singing", "Wonder"]
        assert mesh.get("extras", {}).get("targetNames") == expressions
        assert mesh.get("weights") == [0] * len(expressions), "Neutral facial weights must be zero"
        assert {"Sabrina_Face", "Sabrina_Features", "Sabrina_Trim"} <= names
        for primitive in mesh["primitives"]:
            material = document["materials"][primitive["material"]]
            surface = material["name"]
            if surface in {"Sabrina_Face", "Sabrina_Part_3"}:
                colors = values(document, binary, primitive["attributes"]["COLOR_0"])
                assert len(colors[0]) == 4, f"{surface} needs vertex alpha for skin lighting"
                alpha = [c[3] for c in colors]
                assert min(alpha) < 0.01 and max(alpha) > 0.99, f"Missing hairline fade on {surface}"
                if surface == "Sabrina_Face":
                    # The shader reads the warm tint of the lip and lid rims
                    # from vertex blue, independently of the skin fill in alpha.
                    blue = [c[2] for c in colors]
                    assert 0.87 < min(blue) < 0.90 and max(blue) > 0.99, "Missing facial moisture mask"
                    assert any(0.91 < b < 0.98 for b in blue), "Missing soft edge on lip and lid highlights"
                assert material.get("alphaMode", "OPAQUE") == "OPAQUE"
            if surface in {"Sabrina_Face", "Sabrina_Part_3", "Sabrina_Part_4", "Sabrina_Part_5"}:
                pbr = material["pbrMetallicRoughness"]
                assert pbr.get("metallicFactor", 1) == 0 and pbr.get("roughnessFactor", 1) >= 0.7
                assert "metallicRoughnessTexture" not in pbr, f"Unexpected gloss map on {surface}"
            assert len(primitive["targets"]) == len(expressions)
            count = document["accessors"][primitive["attributes"]["POSITION"]]["count"]
            for index, target in enumerate(primitive["targets"]):
                delta = values(document, binary, target["POSITION"])
                assert len(delta) == count
                maximum = max(sum(x * x for x in row) ** 0.5 for row in delta)
                assert maximum < 0.08
                if surface in {"Sabrina_Face", "Sabrina_Features"}:
                    assert maximum > 0.001, f"{expressions[index]} must move {surface}"
                else:
                    assert maximum < 0.00001, f"{expressions[index]} leaks into {surface}"
    assert len(facial_meshes) == len(hair_meshes) == 1
    validate_groom(document, binary, hair_meshes[0])
    face = next(m for m in document["materials"] if m["name"] == "Sabrina_Face")
    face_map = face["pbrMetallicRoughness"]["baseColorTexture"]["index"]
    material = next(m for m in document["materials"] if m["name"] == "Sabrina_Hair")
    hair_map = material["pbrMetallicRoughness"]["baseColorTexture"]["index"]
    textures = document["textures"]
    assert textures[face_map]["source"] != textures[hair_map]["source"], (
        "Keep the hair atlas separate from the complexion texture."
    )
    print(
        "Sabrina: neutral facial weights and bounded Blink/SoftSmile/Singing/Wonder morphs OK"
    )
    validate_reef()
    validate_crystal()
    print("All character, prop and environment asset contracts passed")


if __name__ == "__main__":
    main()
