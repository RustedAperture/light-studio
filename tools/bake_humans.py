"""Convert the two DNC44 source ZIPs with Blender. See README for credits and usage."""
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import bpy
from mathutils import Vector

bones = ["Hips", "Spine", "Neck"]
for side in ("Left", "Right"):
    bones.extend(side + name for name in ("Arm", "ForeArm", "Hand", "UpLeg", "Leg", "Foot"))
bones.extend(["LeftShoulder", "RightShoulder"])


def control(bone):
    # Fingers and toes inherit their nearest editable ancestor.
    while bone:
        name = bone.name.removeprefix("mixamorig:")
        if name in bones:
            return bones.index(name)
        bone = bone.parent
    raise ValueError("Unmapped skin weight")


def bake(source, output):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.fbx_import(filepath=str(source))
    obj, = (o for o in bpy.context.scene.objects if o.type == "MESH")
    rig = obj.find_armature()
    mesh = obj.data
    mesh.calc_loop_triangles()
    normal_matrix = obj.matrix_world.to_3x3().inverted().transposed()
    points = [obj.matrix_world @ v.co for v in mesh.vertices]
    low, high = min(p.z for p in points), max(p.z for p in points)
    joints = [rig.matrix_world @ rig.data.bones["mixamorig:" + name].head_local for name in bones]
    origin = Vector((joints[0].x, joints[0].y, low))

    def position(p):
        x, y, z = (p - origin) * (2.12 / (high - low))
        return x, z, -y

    groups = [control(rig.data.bones[g.name]) for g in obj.vertex_groups]
    temporary = output.with_suffix(".tmp")
    with temporary.open("wb") as f:
        f.write(struct.pack("<4sII", b"LSH1", len(points), len(mesh.loop_triangles)))
        for p in joints:
            f.write(struct.pack("<3f", *position(p)))
        for v, p in zip(mesh.vertices, points):
            x, y, z = (normal_matrix @ v.normal).normalized()
            weights = {}
            for g in v.groups:
                i = groups[g.group]
                weights[i] = weights.get(i, 0) + g.weight
            total = sum(weights.values())
            if not 0 < len(weights) <= 8 or total <= 0:
                raise ValueError(f"Unexpected influences on vertex {v.index}")
            influences = list(weights.items()) + [(0, 0)] * (8 - len(weights))
            f.write(struct.pack("<6f8B8f", *position(p), x, z, -y,
                                *(i for i, _ in influences),
                                *(w / total for _, w in influences)))
        for tri in mesh.loop_triangles:
            f.write(struct.pack("<3I", *tri.vertices))
    temporary.replace(output)
    print(output, len(points), "vertices", len(mesh.loop_triangles), "triangles")


folder = Path(sys.argv[sys.argv.index("--") + 1]).expanduser()
dest = Path(__file__).resolve().parents[1] / "models"
dest.mkdir(exist_ok=True)
for sex in ("female", "male"):
    with TemporaryDirectory() as tmp, ZipFile(folder / f"basic-human-{sex}.zip") as archive:
        name, = (n for n in archive.namelist() if n.lower().endswith(".fbx"))
        source = Path(tmp) / "source.fbx"
        source.write_bytes(archive.read(name))
        bake(source, dest / f"{sex}.lsh")
