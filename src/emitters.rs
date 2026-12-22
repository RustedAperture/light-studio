use crate::{
    material::Material,
    rig::Rig,
    scene::{Figure, Scene},
    shapes::{Kind, Shape},
};
use glam::Vec3;
use std::{collections::HashMap, f32::consts::PI};

pub type Areas = HashMap<Figure, Vec<(usize, f32)>>;

fn triangles(data: &[[f32; 4]]) -> Vec<(usize, f32)> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let count = data[i + 1][3] as usize;
        i += 2;
        for _ in 0..count {
            let [a, b, c] = [i, i + 2, i + 4].map(|index| Vec3::from_slice(&data[index]));
            result.push((i, (b - a).cross(c - a).length() * 0.5));
            i += 6;
        }
    }
    result
}

pub fn static_areas(models: &crate::models::Models) -> Areas {
    let data: &[[f32; 4]] = bytemuck::cast_slice(&models.data);
    models
        .labels
        .iter()
        .filter_map(|(_, id)| {
            let Figure::Static(start) = *id else {
                return None;
            };
            let start = start as usize;
            Some((*id, triangles(&data[start..data[start][3] as usize])))
        })
        .collect()
}

// Row zero contains total power divided by pi and entry count.
// Triangle offsets are relative to the current instance's BVH root.
pub fn distribution(
    s: &Scene,
    shapes: &[Shape],
    models: &[(String, Figure)],
    rigs: &mut HashMap<Figure, Rig>,
    fixed: &Areas,
) -> Vec<[f32; 4]> {
    let mut table = vec![[0.; 4]];
    let mut total = 0_f64;
    let mut add = |id: usize, offset: usize, area: f32, m: Material| {
        let power =
            m.emission().dot(crate::lighting::LUMA) * area * if m.is_two_sided { 2. } else { 1. };
        if power > 0. {
            total += power as f64;
            table.push([total as f32, id as f32, offset as f32, 0.]);
        }
    };
    let mut triangles_data = Vec::new();
    if !s.room.outline.is_empty() && s.floor.luminance > 0. {
        crate::room::floor_tiles(&s.room.outline, |[a, b, c, d]| {
            for (u, v) in [(b, c), (c, d)] {
                let area = (u - a).perp_dot(v - a).abs() * 0.5;
                if area > 0. {
                    add(1, triangles_data.len(), area, s.floor);
                    triangles_data.extend([[a.x, a.y, u.x, u.y], [v.x, v.y, 0., 0.]]);
                }
            }
        });
    } else if s.is_floor_finite && s.room.outline.is_empty() {
        add(1, 0, s.floor_size.x * s.floor_size.y, s.floor);
    }
    for (i, shape) in shapes.iter().enumerate() {
        let [x, y, z] = shape.size.to_array();
        let area = match shape.kind {
            Kind::Sphere => PI * x * x,
            Kind::Plane => x * y,
            Kind::Block => 2. * (x * y + x * z + y * z),
            Kind::Cylinder => PI * x * (y + 0.5 * x),
        };
        add(2 + i, 0, area, shape.material);
    }
    for (i, f) in s
        .figures
        .iter()
        .filter(|f| s.is_figure_visible && f.is_visible)
        .enumerate()
    {
        let pose = f.pose();
        if pose.material.luminance == 0. {
            continue;
        }
        let id = &models.iter().find(|(name, _)| name == &f.model).unwrap().1;
        let posed;
        let areas = match id {
            Figure::Static(_) => &fixed[id],
            Figure::Local(_) => {
                posed = triangles(rigs.get_mut(id).unwrap().posed_records(pose));
                &posed
            }
        };
        for &(offset, area) in areas {
            add(
                3 + shapes.len() + i,
                offset,
                area * f.scale * f.scale,
                pose.material,
            );
        }
    }
    table[0] = [total as f32, (table.len() - 1) as f32, 0., 0.];
    // Floor triangles follow the CDF, two vec4 rows per triangle.
    table.extend(triangles_data);
    table
}

#[test]
fn output_tracks_area_and_sides() {
    let mut plane = Shape::new(Kind::Plane, 0);
    plane.material.luminance = 20.;
    for (width, two_sided, expected) in [(1., false, 20.), (2., false, 40.), (2., true, 80.)] {
        plane.size = glam::vec3(width, 1., 0.);
        plane.material.is_two_sided = two_sided;
        let data = distribution(
            &Scene::default(),
            &[plane.clone()],
            &[],
            &mut HashMap::new(),
            &Areas::new(),
        );
        assert!((data[0][0] - expected).abs() < 1e-4);
    }
}

#[test]
fn polygon_emission_excludes_the_concave_cutout() {
    use glam::vec2;
    let mut s = Scene::default();
    s.floor.luminance = 2.;
    s.floor.is_two_sided = false;
    s.is_floor_finite = true;
    s.room.outline = vec![
        vec2(0., 0.),
        vec2(2., 0.),
        vec2(2., 1.),
        vec2(1., 1.),
        vec2(1., 2.),
        vec2(0., 2.),
    ];
    let data = distribution(&s, &[], &[], &mut HashMap::new(), &Areas::new());
    assert!((data[0][0] - 6.).abs() < 1e-5);
    let n = data[0][1] as usize;
    for row in &data[1..=n] {
        let offset = n + 1 + row[2] as usize;
        let [x, y, u, v] = data[offset];
        let [a, b, ..] = data[offset + 1];
        assert!(x + u + a <= 3. || y + v + b <= 3.);
    }
}
