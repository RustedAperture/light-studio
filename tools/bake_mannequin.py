"""Run in Blender with BaseMeshRig.blend open and script auto-execution disabled."""
from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix, Vector

body = bpy.data.objects["Basemesh_FullbodyMale"]
rig = body.find_armature()
body.modifiers.remove(body.modifiers["Auto Smooth"])
deform = {bone.name for bone in rig.data.bones if bone.use_deform}
assert all(any(body.vertex_groups[g.group].name in deform and g.weight > 0
               for g in vertex.groups) for vertex in body.data.vertices)

# Keep the legacy Rigify drivers disabled and skin the source vertices in world space.
body.modifiers.remove(body.modifiers["Armature"])
rest = [body.matrix_world @ v.co for v in body.data.vertices]


def aim(start, end, direction, parent):
    pivot = parent @ start
    delta = (parent @ end - pivot).rotation_difference(Vector(direction))
    return Matrix.Translation(pivot) @ delta.to_matrix().to_4x4() @ Matrix.Translation(-pivot) @ parent


def pose(study):
    transforms = {}
    for side, sign in [('L', 1), ('R', -1)]:
        def point(name):
            return rig.matrix_world @ rig.data.bones['DEF-' + name.replace('#', side)].head_local
        a, b, c = map(point, ('upper_arm.#.01', 'forearm.#.01', 'hand.#'))
        upper = aim(a, b, (sign, -.35, -.59 + sign*.33) if study else (sign, 0, 0), Matrix.Identity(4))
        lower = aim(b, c, (.42*sign, -.6, sign) if study else (sign, 0, 0), upper)
        for name in deform:
            if '.'+side not in name:
                continue
            if name.startswith('DEF-upper_arm'):
                transforms[name] = upper
            elif name.startswith(('DEF-forearm', 'DEF-hand', 'DEF-finger', 'DEF-thumb', 'DEF-palm')):
                transforms[name] = lower
    inverse = body.matrix_world.inverted()
    for v, point in zip(body.data.vertices, rest):
        weighted = Vector()
        total = 0.
        for group in v.groups:
            name = body.vertex_groups[group.group].name
            if name in deform:
                weighted += group.weight * (transforms[name] @ point if name in transforms else point)
                total += group.weight
        v.co = inverse @ (weighted / total)
    body.data.update()
    bpy.context.view_layer.update()
    evaluated = body.evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = evaluated.data
    mesh.calc_loop_triangles()
    xyz = np.array([tuple(body.matrix_world @ v.co) for v in mesh.vertices])
    normals = np.array([tuple(v.normal) for v in mesh.vertices])
    xyz[:,2] -= xyz[:,2].min()
    xyz *= 2.12/xyz[:,2].max()
    basis = np.array([[1,0,0],[0,0,-1],[0,1,0]])
    vertices = np.column_stack((xyz @ basis, normals @ basis))
    triangles = vertices[np.array([t.vertices[:] for t in mesh.loop_triangles])]
    # Legacy hand controls can leave finger vertices behind when raising the arms.
    edges = np.diff(triangles[:, [0, 1, 2, 0], :3], axis=1)
    if not np.isfinite(triangles).all() or np.linalg.norm(edges, axis=2).max() > .1:
        raise ValueError("Invalid or stretched geometry in the posed mannequin")
    print("BAKE",study,triangles.shape,xyz.min(0),xyz.max(0))
    return triangles


# Each node starts with bounds and an escape index in vec4 units. A leaf
# stores consecutive triangles so rays can traverse without a GPU stack.
records = []
def build(triangles):
    pos = triangles[:,:,:3]
    lo, hi = pos.min((0,1)), pos.max((0,1))
    start = len(records)
    records.extend([None,None])
    count = len(pos)
    if count <= 4:
        for tri in triangles:
            for vertex in tri:
                records.extend([(*vertex[:3],0),(*vertex[3:],0)])
    else:
        centers = pos.mean(1)
        axis = np.ptp(centers,axis=0).argmax()
        ordered = triangles[centers[:,axis].argsort()]
        build(ordered[:count//2])
        build(ordered[count//2:])
    records[start] = (*lo,len(records))
    records[start+1] = (*hi,count if count<=4 else 0)


for study in (False,True):
    build(pose(study))
out = Path(__file__).resolve().parents[1]/'assets/mannequin.bin'
out.write_bytes(np.asarray(records,dtype='<f4').tobytes())
