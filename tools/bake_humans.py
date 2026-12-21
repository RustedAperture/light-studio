"""Convert Basic Human FBX archives or the BodyChan / BodyKun Blender file. See README for credits and usage."""
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import bpy
from mathutils import Matrix, Vector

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
    joints = [rig.matrix_world @ rig.data.bones["mixamorig:" + name].head_local for name in bones]
    groups = {g.name: control(rig.data.bones[g.name]) for g in obj.vertex_groups}
    write_skin(output, [obj], joints, groups, {})


def bake_body(rig, output):
    names = ["spine", "spine.001", "spine.004"]
    for side in ("L", "R"):
        names.extend(f"{part}.{side}" for part in ("upper_arm", "forearm", "hand", "thigh", "shin", "foot"))
    names.extend(["shoulder.L", "shoulder.R"])
    joints = [rig.matrix_world @ rig.data.bones["DEF-" + name].head_local for name in names]
    groups = {"DEF-" + name: i for i, name in enumerate(names)}
    for i in range(2, 7):
        groups[f"DEF-spine.00{i}"] = 1 if i < 4 else 2
    transforms = {}
    for side, arm, sign in [("L", 3, 1), ("R", 9, -1)]:
        groups["DEF-pelvis." + side] = 0
        groups["DEF-toe." + side] = arm + 5
        for name in ("upper_arm", "forearm", "thigh", "shin"):
            key = f"DEF-{name}.{side}"
            groups[key + ".001"] = groups[key]
        for bone in rig.data.bones:
            if bone.name.endswith("." + side) and bone.name.startswith(("DEF-f_", "DEF-palm", "DEF-thumb")):
                groups[bone.name] = arm + 2

        # The app binds shoulders horizontally. Keep each segment length and
        # rotate its weighted vertices and normals into the same bind frame.
        target = joints[arm]
        for i in range(arm, arm + 3):
            start = joints[i]
            end = (joints[i + 1] if i < arm + 2 else
                   rig.matrix_world @ rig.data.bones["DEF-hand." + side].tail_local)
            axis = Vector((sign, 0, 0))
            rotation = (end - start).rotation_difference(axis).to_matrix().to_4x4()
            transforms[i] = Matrix.Translation(target) @ rotation @ Matrix.Translation(-start)
            joints[i] = target
            target = target + axis * (end - start).length
    meshes = [o for o in rig.children if o.type == "MESH"]
    write_skin(output, meshes, joints, groups, transforms)


def write_skin(output, meshes, joints, groups, transforms):
    vertices, triangles = [], []
    for obj in meshes:
        mesh = obj.data
        mesh.calc_loop_triangles()
        offset = len(vertices)
        triangles.extend(tuple(offset + i for i in tri.vertices) for tri in mesh.loop_triangles)
        normal_matrix = obj.matrix_world.to_3x3().inverted().transposed()
        for v in mesh.vertices:
            p = obj.matrix_world @ v.co
            n = (normal_matrix @ v.normal).normalized()
            weights = {}
            for g in v.groups:
                if g.weight > 0:
                    i = groups[obj.vertex_groups[g.group].name]
                    weights[i] = weights.get(i, 0) + g.weight
            # The two rigid waist shells meet at the same height. The reduced
            # spine needs matching weights on both lips to keep that seam closed.
            if transforms and obj.name in {"core", "trunk", "Tummy", "Hips"}:
                low, high = joints[6].z, joints[1].z + (joints[2].z - joints[1].z) * 0.45
                t = min(1., max(0., (p.z - low) / (high - low)))
                weights = {0: 1 - t, 1: t}
            # BodyChan has open hip sockets. Blend the mating rims together.
            if transforms and obj.name in {"Thighs", "Hips"}:
                hip = 6 if p.x > 0 else 12
                upper = joints[hip].z
                t = (upper - p.z) / (upper - joints[hip + 1].z)
                if -0.08 < t < 0.3:
                    influence = (t + 0.08) / 0.38
                    if obj.name == "Hips":
                        influence *= min(1., abs(p.x) / abs(joints[hip].x))
                    weights = {0: 1 - influence, hip: influence}
            total = sum(weights.values())
            if not 0 < len(weights) <= 8 or total <= 0:
                raise ValueError(f"Unexpected influences on {obj.name} vertex {v.index}")
            influences = [(i, w / total) for i, w in weights.items()]
            if transforms:
                pos, normal = Vector(), Vector()
                for i, w in influences:
                    t = transforms.get(i)
                    pos += (t @ p if t else p) * w
                    normal += (t.to_3x3() @ n if t else n) * w
                p, n = pos, normal.normalized()
            vertices.append((p, n, influences))
    low = min(p.z for p, _, _ in vertices)
    high = max(p.z for p, _, _ in vertices)
    origin = Vector((joints[0].x, joints[0].y, low))

    def position(p):
        x, y, z = (p - origin) * (2.12 / (high - low))
        return x, z, -y

    temporary = output.with_suffix(".tmp")
    with temporary.open("wb") as f:
        f.write(struct.pack("<4sII", b"LSH1", len(vertices), len(triangles)))
        for p in joints:
            f.write(struct.pack("<3f", *position(p)))
        for p, (x, y, z), influences in vertices:
            influences += [(0, 0)] * (8 - len(influences))
            f.write(struct.pack("<6f8B8f", *position(p), x, z, -y,
                                *(i for i, _ in influences), *(w for _, w in influences)))
        for tri in triangles:
            f.write(struct.pack("<3I", *tri))
    temporary.replace(output)
    print(output, len(vertices), "vertices", len(triangles), "triangles")


source_path = Path(sys.argv[sys.argv.index("--") + 1]).expanduser().resolve()
dest = Path(__file__).resolve().parents[1] / "models"
dest.mkdir(exist_ok=True)
if source_path.suffix.lower() == ".blend":
    bpy.ops.wm.open_mainfile(filepath=str(source_path), load_ui=False, use_scripts=False)
    for label in ("BodyChan", "BodyKun"):
        collection = bpy.data.collections[label + "_Rig"]
        rig, = (o for o in collection.objects if o.type == "ARMATURE")
        bake_body(rig, dest / f"{label.lower()}.lsh")
else:
    for sex in ("female", "male"):
        with TemporaryDirectory() as tmp, ZipFile(source_path / f"basic-human-{sex}.zip") as archive:
            name, = (n for n in archive.namelist() if n.lower().endswith(".fbx"))
            source = Path(tmp) / "source.fbx"
            source.write_bytes(archive.read(name))
            bake(source, dest / f"{sex}.lsh")
