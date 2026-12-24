use super::{
    N, NAMES, PARENT, Rig,
    bvh::{self, Vertex},
    human::Human,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use glam::{Affine3A, Quat, Vec3};
use std::collections::{HashMap, HashSet};

pub(super) struct Skeleton {
    pub joints: Vec<Joint>,
    weights: Vec<Vec<(usize, f32)>>,
    shoulders: Vec<(usize, usize, usize)>,
}

pub(super) struct Joint {
    name: String,
    parent: Option<usize>,
    pub pivot: Vec3,
    frame: Quat,
    is_finger: bool,
    is_editable: bool,
}

fn vector(v: ufbx::Vec3) -> Vec3 {
    Vec3::new(v.x as _, v.y as _, v.z as _)
}
fn rotation(a: Vec3) -> Quat {
    Quat::from_euler(
        glam::EulerRot::ZXY,
        a.z.to_radians(),
        a.x.to_radians(),
        a.y.to_radians(),
    )
}
fn is_finger(name: &str) -> bool {
    let n = name.rsplit(':').next().unwrap_or(name);
    ["LeftHand", "RightHand"].iter().any(|prefix| {
        n.strip_prefix(prefix).is_some_and(|tail| {
            ["Thumb", "Index", "Middle", "Ring", "Pinky"]
                .iter()
                .any(|p| tail.starts_with(p))
        })
    })
}
impl Skeleton {
    pub fn transforms(&self, angles: &[Vec3], root: Vec3, translation: Vec3) -> Vec<Affine3A> {
        let base = Affine3A::from_rotation_translation(rotation(root), translation);
        let mut world = Vec::with_capacity(self.joints.len());
        for (index, (j, &a)) in self.joints.iter().zip(angles).enumerate() {
            let parent = j.parent.map_or(base, |i| world[i]);
            let mut q = j.frame * rotation(a) * j.frame.conjugate();
            for &(clavicle, arm, elbow) in &self.shoulders {
                if index != clavicle {
                    continue;
                }
                let upper = &self.joints[arm];
                let axis = self.joints[elbow].pivot - upper.pivot;
                let turn = upper.frame * rotation(angles[arm]) * upper.frame.conjugate();
                let elevation = |v: Vec3| Vec3::NEG_Y.angle_between(v);
                let lift = (elevation(turn * axis) - elevation(axis)) * 0.18;
                q = Quat::from_rotation_z((upper.pivot.x - j.pivot.x).signum() * lift) * q;
            }
            world.push(parent * Affine3A::from_rotation_translation(q, j.pivot - q * j.pivot));
        }
        world
    }
    pub fn deform(&self, transforms: &[Affine3A], v: [f32; 4], n: [f32; 4]) -> (Vec3, Vec3) {
        let mut p = Vec3::ZERO;
        let mut normal = Vec3::ZERO;
        for &(i, w) in &self.weights[v[3] as usize] {
            p += transforms[i].transform_point3(Vec3::from_slice(&v)) * w;
            normal += transforms[i].transform_vector3(Vec3::from_slice(&n)) * w;
        }
        (p, normal.normalize_or_zero())
    }
}

impl Rig {
    pub fn is_imported(&self) -> bool {
        self.surface.imported.is_some()
    }
    pub fn joint_names(&self, is_hand_posing: bool) -> Vec<(usize, String)> {
        if let Some(s) = &self.surface.imported {
            s.joints
                .iter()
                .enumerate()
                .filter(|(_, j)| j.is_editable && (is_hand_posing || !j.is_finger))
                .map(|(i, j)| (N + i, j.name.clone()))
                .collect()
        } else {
            NAMES
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.to_string()))
                .collect()
        }
    }
    pub fn joint_positions(&self) -> Vec<Vec3> {
        if let Some(s) = &self.surface.imported {
            let transforms = s.transforms(&self.bones, self.angles[0], self.translation);
            let mut positions = vec![Vec3::ZERO; N];
            positions.extend(
                s.joints
                    .iter()
                    .zip(transforms)
                    .map(|(j, t)| t.transform_point3(j.pivot)),
            );
            positions
        } else {
            let t = self
                .surface
                .transforms(&self.pivots, &self.angles, self.translation);
            (0..N)
                .map(|i| t[i].transform_point3(self.pivots[i]))
                .collect()
        }
    }
    pub fn segments(&self) -> Vec<(usize, usize)> {
        if let Some(s) = &self.surface.imported {
            s.joints
                .iter()
                .enumerate()
                .filter_map(|(i, j)| j.parent.map(|p| (N + i, N + p)))
                .collect()
        } else {
            PARENT.iter().copied().enumerate().skip(1).collect()
        }
    }
}
pub enum Imported {
    Rigged(Box<Rig>),
    Static(Vec<[f32; 4]>),
}

pub fn load(bytes: &[u8], offset: usize) -> Result<Imported, String> {
    let mut options = ufbx::LoadOpts {
        file_format: ufbx::FileFormat::Fbx,
        target_axes: ufbx::axes_right_handed_y_up(),
        generate_missing_normals: true,
        clean_skin_weights: true,
        ignore_animation: true,
        ignore_embedded: true,
        node_depth_limit: 256,
        ..Default::default()
    };
    options.temp_allocator.memory_limit = 256 << 20;
    options.result_allocator.memory_limit = 512 << 20;
    let scene = ufbx::load_memory(bytes, options)
        .map_err(|e| format!("Cannot read FBX: {}", e.description))?;
    if !scene.meshes.iter().any(|m| !m.skin_deformers.is_empty()) {
        return static_mesh(&scene, offset).map(Imported::Static);
    }
    Rig::from_skin(&scene, bytes, offset).map(|r| Imported::Rigged(Box::new(r)))
}

fn static_mesh(scene: &ufbx::Scene, offset: usize) -> Result<Vec<[f32; 4]>, String> {
    let mut triangles = Vec::new();

    // Several furniture parts can instance the same mesh with different transforms.
    for node in &scene.nodes {
        let Some(mesh) = &node.mesh else { continue };
        append_mesh(&mut triangles, mesh, &node.geometry_to_world, 0)?;
    }
    bvh::static_records(triangles, offset, false)
}

fn append_mesh(
    triangles: &mut Vec<[Vertex; 3]>,
    mesh: &ufbx::Mesh,
    transform: &ufbx::Matrix,
    start: usize,
) -> Result<(), String> {
    let mut indices = Vec::new();
    if triangles.len() + mesh.num_triangles > 500_000 {
        return Err("Over 500,000 triangles".into());
    }

    let normals = ufbx::matrix_for_normals(transform);
    for &face in &mesh.faces {
        let count = ufbx::triangulate_face_vec(&mut indices, mesh, face) as usize;
        for tri in indices[..3 * count].as_chunks::<3>().0 {
            let mut vertices = tri.map(|i| {
                let index = i as usize;
                Vertex {
                    index: start + mesh.vertex_indices[index] as usize,
                    pos: vector(ufbx::transform_position(
                        transform,
                        mesh.vertex_position[index],
                    )),
                    normal: vector(ufbx::transform_direction(
                        &normals,
                        mesh.vertex_normal[index],
                    ))
                    .normalize_or_zero(),
                }
            });
            if vertices
                .iter()
                .any(|v| !v.pos.is_finite() || !v.normal.is_finite())
            {
                return Err("Invalid FBX geometry.".into());
            }
            let [a, b, c] = vertices.map(|v| v.pos);
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            for v in &mut vertices {
                if v.normal == Vec3::ZERO {
                    v.normal = normal;
                }
            }
            triangles.push(vertices);
        }
    }
    Ok(())
}
impl Rig {
    fn from_skin(scene: &ufbx::Scene, bytes: &[u8], offset: usize) -> Result<Self, String> {
        let mut binds = HashMap::new();
        for c in &scene.skin_clusters {
            if let Some(b) = &c.bone_node {
                binds.insert(b.element.typed_id, c.bind_to_world);
            }
        }
        if binds.is_empty() {
            return Err("Choose an FBX with a skinned skeleton.".into());
        }
        let mut included = HashSet::new();
        for node in &scene.nodes {
            if node.bone.is_none() && !binds.contains_key(&node.element.typed_id) {
                continue;
            }
            let mut current = Some(node);
            while let Some(n) = current {
                if n.is_root || !included.insert(n.element.typed_id) {
                    break;
                }
                current = n.parent.as_deref();
            }
        }
        if included.len() > 4096 {
            return Err("FBX exceeds 4096 skeleton nodes.".into());
        }
        let mut nodes: Vec<_> = scene
            .nodes
            .iter()
            .filter(|n| included.contains(&n.element.typed_id))
            .collect();
        nodes.sort_by_key(|n| n.node_depth);
        let mut ids = HashMap::new();
        let mut joints = vec![];
        for n in nodes {
            let id = n.element.typed_id;
            let bind = binds.get(&id).unwrap_or(&n.node_to_world);
            let t = ufbx::matrix_to_transform(bind);
            let q = t.rotation;
            let frame = Quat::from_xyzw(q.x as _, q.y as _, q.z as _, q.w as _).normalize();
            let pivot = vector(t.translation);
            if !frame.is_finite() || !pivot.is_finite() {
                return Err("Invalid FBX bone transform.".into());
            }
            let name = n.element.name.to_string();
            let parent = n
                .parent
                .as_ref()
                .and_then(|p| ids.get(&p.element.typed_id).copied());
            ids.insert(id, joints.len());
            joints.push(Joint {
                parent,
                pivot,
                frame,
                is_finger: is_finger(&name),
                name,
                is_editable: binds.contains_key(&id)
                    || n.bone.is_some()
                        && n.children
                            .iter()
                            .any(|c| included.contains(&c.element.typed_id)),
            });
        }
        let mut shoulders = vec![];
        for side in ["Left", "Right"] {
            let find = |suffix: &str| {
                let name = format!("mixamorig:{side}{suffix}");
                joints.iter().position(|j| j.name == name)
            };
            if let (Some(c), Some(a), Some(e)) = (find("Shoulder"), find("Arm"), find("ForeArm"))
                && joints[a].parent == Some(c)
                && joints[e].parent == Some(a)
                && joints[e].pivot.distance(joints[a].pivot) > 1e-6
            {
                shoulders.push((c, a, e));
            }
        }
        let mut weights = vec![];
        let mut triangles = vec![];

        for mesh in &scene.meshes {
            let Some(skin) = mesh.skin_deformers.first() else {
                continue;
            };
            if mesh.skin_deformers.len() != 1 || skin.vertices.len() != mesh.num_vertices {
                return Err("Unsupported FBX skin layers.".into());
            }
            if triangles.len() + mesh.num_triangles > 500_000
                || weights.len() + mesh.num_vertices > 1_500_000
            {
                return Err("FBX exceeds the 500,000 triangle mesh budget.".into());
            }
            let start = weights.len();
            let mut clusters = vec![];
            for c in &skin.clusters {
                let node = c.bone_node.as_ref().ok_or("Missing FBX bone.")?;
                clusters.push(ids[&node.element.typed_id]);
            }
            for v in &skin.vertices {
                let mut influences = vec![];
                let mut sum = 0.;
                for i in v.weight_begin..v.weight_begin + v.num_weights {
                    let w = skin.weights[i as usize];
                    let weight = w.weight as f32;
                    if weight > 0. {
                        influences.push((clusters[w.cluster_index as usize], weight));
                        sum += weight;
                    }
                }
                if !sum.is_finite() || sum <= 0. {
                    return Err("FBX contains vertices without usable bone weights.".into());
                }
                for (_, w) in &mut influences {
                    *w /= sum;
                }
                weights.push(influences);
            }
            // Use the bind frame even if the exported scene opens mid-animation.
            let c = skin.clusters.first().ok_or("Empty skin.")?;
            let bind = ufbx::matrix_mul(&c.bind_to_world, &c.geometry_to_bone);
            append_mesh(&mut triangles, mesh, &bind, start)?;
        }
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for v in triangles.iter().flatten() {
            lo = lo.min(v.pos);
            hi = hi.max(v.pos);
        }
        let scale = 2.12 / (hi.y - lo.y);
        if !scale.is_finite() || scale <= 0. {
            return Err("No usable skinned FBX geometry.".into());
        }
        let origin = ((lo + hi) * 0.5).with_y(lo.y);
        for p in triangles
            .iter_mut()
            .flatten()
            .map(|v| &mut v.pos)
            .chain(joints.iter_mut().map(|j| &mut j.pivot))
        {
            *p = (*p - origin) * scale;
            if !p.is_finite() {
                return Err("Invalid FBX scale.".into());
            }
        }
        let mut records = vec![];
        bvh::build(&mut triangles, offset, &mut records);
        let surface = Human::imported(
            BASE64_STANDARD.encode(bytes).into(),
            Skeleton {
                joints,
                weights,
                shoulders,
            },
        );
        let mut rig = Self::from_surface(records, offset, false, [Vec3::ZERO; N], surface);
        rig.selected = rig
            .joint_names(false)
            .first()
            .ok_or("No editable FBX bones.")?
            .0;
        Ok(rig)
    }
}

#[test]
fn fbx_unknown_root_and_five_finger_hands() {
    let mut objects = String::from(
        r#"
    Model: 1, "Model::Body", "Mesh" {}
    Geometry: 2, "Geometry::Body", "Mesh" {
        Vertices: *9 { a: 0,0,0,1,0,0,0,1,0 }
        PolygonVertexIndex: *3 { a: 0,1,-3 }
    }
    Deformer: 3, "Deformer::Skin", "Skin" {}
    "#,
    );
    let mut connections = String::from("C: \"OO\",1,0\nC: \"OO\",2,1\nC: \"OO\",3,2\n");
    let mut names = vec!["Tail".to_owned()];
    for side in ["Left", "Right"] {
        for finger in ["Thumb", "Index", "Middle", "Ring", "Pinky"] {
            names.push(format!("mixamorig:{side}Hand{finger}1"));
        }
    }
    for (i, name) in names.iter().enumerate() {
        let id = 10 + i;
        let cluster = 100 + i;
        objects += &format!(
            r#"
        Model: {id}, "Model::{name}", "LimbNode" {{}}
        Deformer: {cluster}, "SubDeformer::", "Cluster" {{
            Transform: *16 {{ a: 1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1 }}
            TransformLink: *16 {{ a: 1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1 }}
            Indexes: *3 {{ a: 0,1,2 }}
            Weights: *3 {{ a: 1,1,1 }}
        }}
        "#
        );
        let parent = if i == 0 { 0 } else { 10 };
        connections +=
            &format!("C: \"OO\",{id},{parent}\nC: \"OO\",{cluster},3\nC: \"OO\",{id},{cluster}\n");
    }
    let data = format!(
        "; FBX 7.4.0 project file\nObjects: {{\n{objects}\n}}\nConnections: {{\n{connections}\n}}\n"
    );
    let Imported::Rigged(mut rig) = load(data.as_bytes(), 0).unwrap() else {
        panic!("Expected rig")
    };
    assert_eq!(rig.joint_names(false), vec![(N, "Tail".into())]);
    assert_eq!(rig.joint_names(true).len(), 11);
    let before = rig.records().to_vec();
    rig.selected = N;
    rig.axis = 2;
    rig.set_angle(90.);
    let posed = rig.update().unwrap();
    assert!(posed[0][0] < before[0][0] - 0.9);
    rig.reset_pose();
    assert!((rig.update().unwrap()[0][0] - before[0][0]).abs() < 1e-5);
}
