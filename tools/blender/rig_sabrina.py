# Copyright (c) 2026 Luka Dežulović
# SPDX-License-Identifier: Apache-2.0
"""Replace selected animation clips on the saved Sabrina rig.

Normal character exports use the actions already in the Blender file.
Run this only when changing the choreography below, on a copy of the file.
"""

import math
import sys

import bpy
from mathutils import Quaternion, Vector

TILT = math.radians(35)
# End frames at 30 FPS, in the order used by contact exports and SabrinaPose.
CLIPS = {
    "Idle": 96,
    "Swim": 54,
    "Turn_Left": 48,
    "Turn_Right": 48,
    "Sing": 96,
    "Wave": 36,
    "Hurt": 48,
    "Throw": 48,
    "Dive": 54,
    "Greeting": 180,  # Credits only, outside the simulation contact table.
}
FINGERS = ("Thumb", "Index", "Mid", "Ring", "Pinky")


GLIDE_CLIPS = ("Swim", "Turn_Left", "Turn_Right")
SWIMMING_CLIPS = ("Idle", *GLIDE_CLIPS, "Dive")


def smooth(a, b, value):
    t = max(0.0, min(1.0, (value - a) / (b - a)))
    return t * t * (3 - 2 * t)


def stroke_path(t, keys):
    for (a, start), (b, end) in zip(keys, keys[1:]):
        if t <= b:
            return Vector(start).lerp(Vector(end), smooth(a, b, t))
    return Vector(keys[-1][1])


def swimming_posture(turn, name, phase):
    """Lead the tail beat with the chest and keep the gaze steadier than the torso."""
    pitch = Vector((0, 1, 0))
    # Positive pitch folds the torso toward the belly. Lead with the ribs,
    # then let the waist follow into the first tail joint.
    dive = name == "Dive"
    effort = {"Idle": 0.6, "Dive": 0.85}.get(name, 1.0)
    waist = math.radians(4.5) * effort * math.sin(phase)
    ribs = math.radians(4) * effort * math.sin(phase + 1.2)
    turn("Spine", pitch, waist + math.radians(7 if dive else 0))
    turn("Chest", pitch, ribs + math.radians(5 if dive else 0))
    torso = Vector((math.cos(TILT), 0, math.sin(TILT)))
    roll = math.radians(5) * effort * math.cos(phase)
    turn("Chest", torso, roll)
    # Share gaze stabilization between neck and skull, with a slight nod.
    nod = math.radians(1.8) * effort * math.sin(phase - 0.6)
    turn("Neck", pitch, -0.20 - 0.35 * (waist + ribs) - (0.07 if dive else 0))
    turn("Neck", torso, -0.6 * roll)
    turn("Head", pitch, -0.47 - 0.3 * (waist + ribs) + nod - (0.10 if dive else 0))


def shoulder_motion(name, phase, sign, front):
    """Raise the collarbone on a reach and slide the shoulder around the ribs."""
    torso = Vector((math.cos(TILT), 0, math.sin(TILT)))
    reach = math.cos(phase)
    lift = 4 + reach if name == "Dive" else 2 * reach
    forward = (4 + 1.5 * math.sin(phase) if name == "Dive" else 3 * math.sin(phase))
    return (Quaternion(front, sign * math.radians(lift))
            @ Quaternion(torso, -sign * math.radians(forward)))


def greeting_arm(side, seconds, glide, wrist):
    """Return arm and wrist angles in degrees, and palm rotation in radians."""
    # The near hand waves twice. The other arm sculls, then both open
    # for the turn, draw in to spin and fan out to slow the exit.
    palm_turn = 0.0
    if side == "R":
        wave = smooth(0.7, 1.0, seconds) * (1 - smooth(2.2, 2.6, seconds))
        palm_turn = -0.85 * wave
        sway = math.sin(math.tau * (seconds - 0.9) / 0.78)
        wrist += wave * (8 + 14 * math.sin(math.tau * (seconds - 1.0) / 0.78))
        poses = [
            (0, glide), (0.50, (45, 50, 68)),
            (0.95, (26, 107, 80)), (2.20, (29, 110, 83)),
            (2.85, (42, 48, 62)), (3.55, (20, 24, 25)),
            (4.38, (65, 20, 67)), (5.14, (29, 32, 29)), (6, glide),
        ]
        angles = stroke_path(seconds, poses)
        angles.z += wave * 13 * sway
    else:
        angles = stroke_path(seconds, [
            (0, glide), (1.25, (42, 14, 30)), (2.65, (55, 11, 24)),
            (3.65, (32, 65, 23)), (4.50, (61, 31, 74)),
            (5.28, (21, 12, 21)), (6, glide),
        ])
    return angles, wrist, palm_turn


def animate_arms(rig, name, t, stroke_phase, greeting_seconds=None):
    shoulder_axis = Vector((-math.sin(TILT), 0, math.cos(TILT)))
    front = Vector((math.sin(TILT), 0, -math.cos(TILT)))
    for side, sign in (("L", 1), ("R", -1)):
        phase = stroke_phase + sign * 0.25
        idle = (72 + 5 * math.sin(phase), 5 + 7 * math.cos(phase), 22 + 10 * math.sin(phase + 0.6))
        angles = idle
        wrist = -8 + 5 * math.sin(phase + 0.8)
        curl = 0.04
        palm_turn = 0.0
        # Water drag delays the elbow and then the wrist behind the shoulder.
        if name in GLIDE_CLIPS:
            angles = (66 + 3 * math.sin(phase), 7 + 2 * math.cos(phase),
                      21 + 9 * math.cos(phase - 0.7))
            wrist = -5 + 4 * math.cos(phase - 1.3)
            if greeting_seconds is not None:
                angles, wrist, palm_turn = greeting_arm(side, greeting_seconds, angles, wrist)
        elif name == "Idle":
            angles = (idle[0], idle[1], 31 + 14 * math.cos(phase - 0.7))
            wrist = -8 + 6 * math.cos(phase - 1.3)
        elif name == "Dive":
            angles = (80 + math.sin(phase), 145 + 5 * math.sin(phase + 0.6),
                      16 + 6 * math.sin(phase - 0.1))
            wrist = -8 + 6 * math.sin(phase - 1.3)
        elif name == "Wave":
            angles = stroke_path(t, [
                (0, idle), (0.10, (70, 60, 85)), (0.24, (78 if side == "L" else 84, 140, 8)),
                (0.43, (80, 130, 15)), (0.72, (65, 40, 45)), (1, idle),
            ])
            wrist = 38 * smooth(0.1, 0.24, t) * (1 - smooth(0.43, 0.8, t))
        elif name == "Throw" and side == "R":
            angles = stroke_path(t, [
                (0, idle), (0.25, (70, 40, 80)), (0.54, (74, 35, 95)),
                (1.1 / 1.6, (86, 140, 8)), (0.80, (80, 122, 15)), (1, idle),
            ])
            curl += 0.08 * smooth(0, 0.25, t) * (1 - smooth(0.59, 1.1 / 1.6, t))
        elif name == "Throw":
            angles = stroke_path(t, [
                (0, idle), (0.25, (55, 65, 65)), (0.54, (55, 65, 65)),
                (1.1 / 1.6, (42, 25, 35)), (0.80, (48, 20, 30)), (1, idle),
            ])
        elif name == "Sing":
            angles = (58 + 5 * math.sin(phase), 18, 45 + 8 * math.sin(phase))
        elif name == "Hurt":
            angles = (68, 20, 25 + 30 * math.sin(math.pi * t) ** 2)
        # Pose keys are degrees: shoulder drop, forward swing, elbow hinge bend.
        drop, swing, bend = map(math.radians, angles)
        # Share more overhead rotation with the shoulder girdle during dives.
        share = 0.225 if name == "Dive" else 0.18
        clavicle_swing = max(0, swing - math.radians(55)) * share

        clavicle = rig.pose.bones[f"Clavicle_{side}"]
        clavicle_rest = clavicle.bone.matrix_local.to_quaternion()
        shoulder = Quaternion((0, 1, 0), -clavicle_swing)
        if name in SWIMMING_CLIPS:
            shoulder = shoulder_motion(name, phase, sign, front) @ shoulder
            curl += 0.035 * (1 - math.cos(phase - 1.6))
        clavicle.rotation_quaternion = clavicle_rest.inverted() @ shoulder @ clavicle_rest
        upper = rig.pose.bones[f"UpperArm_{side}"]
        rest = upper.bone.matrix_local.to_quaternion()
        rotation = Quaternion((0, 1, 0), -(swing - clavicle_swing)) @ Quaternion(shoulder_axis, sign * drop)
        upper.rotation_quaternion = rest.inverted() @ rotation @ rest
        # Keep the reach, but undo part of the axial twist on the deltoid alone.
        _, twist = upper.rotation_quaternion.normalized().to_swing_twist("Y")
        rig.pose.bones[f"Shoulder_{side}"].rotation_quaternion = Quaternion((0, 1, 0), -0.48 * twist)
        hinge = Vector((0, sign, 0)).cross(front)
        for name_part, angle in (("Forearm", bend), ("Hand", math.radians(wrist))):
            bone = rig.pose.bones[f"{name_part}_{side}"]
            local = bone.bone.matrix_local.to_quaternion().inverted() @ hinge
            bone.rotation_quaternion = Quaternion(local, angle)
            if name_part == "Forearm" and palm_turn:
                bone.rotation_quaternion @= Quaternion((0, 1, 0), palm_turn)
        # Half-angle skin support preserves elbow thickness under linear skinning.
        # It is not a parent of the forearm, so hand trajectories stay unchanged.
        rig.pose.bones[f"Elbow_{side}"].rotation_quaternion = Quaternion().slerp(
            rig.pose.bones[f"Forearm_{side}"].rotation_quaternion, 0.5
        )
        for finger in FINGERS:
            for i in range(1, 4):
                bone = rig.pose.bones[f"{finger}_{side}_{i}"]
                axis = bone.bone.matrix_local.to_quaternion().inverted() @ hinge
                bone.rotation_quaternion = Quaternion(axis, curl)


def animate(rig, clips):
    rig.animation_data_create()
    pitch_axis = Vector((0, 1, 0))
    for clip in clips:
        end = CLIPS[clip]
        if old := bpy.data.actions.get(clip):
            bpy.data.actions.remove(old)
        action = bpy.data.actions.new(clip)
        # Four standard swim strokes carry the six-second credits gesture.
        greeting = clip == "Greeting"
        name = "Swim" if greeting else clip
        action.use_fake_user = True
        rig.animation_data.action = action
        previous = {}
        # Include the exact crystal release at 1.1 seconds even between regular keys.
        frames = sorted(set(range(0, end + 1, 2)) | ({33} if name == "Throw" else set()))
        for frame in frames:
            t = frame / end
            phase, pulse = t * math.tau, math.sin(math.pi * t) ** 2
            if greeting:
                phase *= 4
            for b in rig.pose.bones:
                b.rotation_mode = "QUATERNION"
                b.rotation_quaternion = Quaternion()

            def turn(bone_name, axis, angle):
                b = rig.pose.bones[bone_name]
                local = b.bone.matrix_local.to_quaternion().inverted() @ axis
                rotation = Quaternion(local, angle)
                if name in SWIMMING_CLIPS:
                    rotation = b.rotation_quaternion @ rotation
                b.rotation_quaternion = rotation

            if name in SWIMMING_CLIPS:
                swimming_posture(turn, name, phase)
            else:
                turn("Spine", pitch_axis, 0.018 * math.sin(phase))
                turn("Chest", pitch_axis, 0.025 * math.sin(phase + 0.5))
                turn("Neck", pitch_axis, -0.20)
                turn("Head", pitch_axis, -0.47 + 0.012 * math.sin(phase))
            for i in range(1, 7):
                amplitude = (0.11 if name == "Idle" else 0.17) * (0.55 + i * 0.12)
                resting_bend = TILT * {1: 0.35, 2: 0.35, 3: 0.30}.get(i, 0.0)
                turn(f"Tail_{i}", pitch_axis, resting_bend + amplitude * math.sin(phase - i * 0.58))
                if i in (5, 6):
                    b = rig.pose.bones[f"Tail_{i}"]
                    b.rotation_quaternion @= Quaternion((0, 1, 0), math.radians(35))
            for side, sign in (("L", 1), ("R", -1)):
                turn(f"Fluke_{side}", pitch_axis, 0.12 * math.sin(phase - 3.6 + sign * 0.25))
                rig.pose.bones[f"Fluke_{side}"].rotation_quaternion @= Quaternion(
                    (0, 0, 1), sign * 0.045 * math.sin(phase - 3.0)
                )
                turn(f"FlukeTip_{side}", pitch_axis, 0.16 * math.sin(phase - 4.2 + sign * 0.25))
                for fin in ("HipFin", "LowerFin"):
                    for i in (1, 2):
                        turn(f"{fin}_{side}_{i}", pitch_axis,
                             (0.06 + i * 0.025) * math.sin(phase - i * 0.8 + sign * 0.5))
            if name == "Hurt":
                turn("Chest", pitch_axis, -0.18 * pulse)
            if name.startswith("Turn"):
                turn("Chest", Vector((0, 0, 1)), (0.16 if name == "Turn_Left" else -0.16) * pulse)
            if name == "Wave":
                turn("Chest", pitch_axis, 0.055 * smooth(0, 0.1, t)
                     - 0.11 * smooth(0.1, 0.22, t) + 0.055 * smooth(0.43, 1, t))
            if name == "Throw":
                turn("Chest", Vector((0, 0, 1)), 0.07 * smooth(0, 0.5, t)
                     - 0.13 * smooth(0.57, 1.1 / 1.6, t) + 0.06 * smooth(0.78, 1, t))
            seconds = frame / 30 if greeting else None
            if greeting:
                look = smooth(0, 0.85, seconds) * (1 - smooth(2.3, 3.15, seconds))
                nod = smooth(1.0, 1.35, seconds) * (1 - smooth(1.35, 1.9, seconds))
                torso = Vector((math.cos(TILT), 0, math.sin(TILT)))
                turn("Chest", torso, -0.10 * look)
                turn("Neck", torso, -0.16 * look)
                turn("Head", pitch_axis, 0.11 * nod)
            animate_arms(rig, name, t, phase, seconds)
            for b in rig.pose.bones:
                if not b.name.startswith("Hair_"):
                    if b.name in previous:
                        b.rotation_quaternion.make_compatible(previous[b.name])
                    previous[b.name] = b.rotation_quaternion.copy()
                    b.keyframe_insert("rotation_quaternion", frame=frame, group=b.name)
        for layer in action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    for curve in bag.fcurves:
                        for key in curve.keyframe_points:
                            key.interpolation = "LINEAR"
    rig.animation_data.action = bpy.data.actions["Idle"]
    bpy.context.scene.frame_set(0)


def main():
    options = {
        "--greeting": ("Greeting",),
        "--swimming-poses": SWIMMING_CLIPS,
        "--actions-only": CLIPS,
    }
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if len(args) != 1 or args[0] not in options:
        raise ValueError("Choose one set of actions to replace: " + ", ".join(options))

    rigs = [obj for obj in bpy.context.scene.objects if obj.type == "ARMATURE"]
    if len(rigs) != 1 or rigs[0].get("asset_id") != "sabrina" or not bpy.data.filepath:
        raise RuntimeError("Open the saved Sabrina source before replacing actions")
    animate(rigs[0], options[args[0]])
    bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath)


if __name__ == "__main__":
    main()
