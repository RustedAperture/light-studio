use super::*;
use emath::{Pos2, Rect};
use glam::{Quat, Vec3};

pub const RADIUS: f32 = 85.;

#[derive(Clone, Copy)]
pub enum Kind {
    Axis(usize, camera::Ring),
    View,
    Trackball,
}

pub struct Rotation {
    pub kind: Kind,
    pub degrees: f32,
    initial: Vec3,
    center: Pos2,
    pub last: Pos2,
    radians: f32,
    spin: Quat,
}

impl Rotation {
    pub fn new(kind: Kind, initial: Vec3, center: Pos2, last: Pos2) -> Self {
        Self {
            kind,
            initial,
            center,
            last,
            degrees: 0.,
            radians: 0.,
            spin: Quat::IDENTITY,
        }
    }
    pub fn axis(&self) -> Option<usize> {
        if let Kind::Axis(i, _) = self.kind {
            Some(i)
        } else {
            None
        }
    }
    fn turn(&mut self, c: camera::Camera, view: Rect, p: Pos2, is_shift: bool) -> (Vec3, f32) {
        let speed = if is_shift { 0.1 } else { 1. };
        let prev = std::mem::replace(&mut self.last, p);
        let (normal, angle) = match self.kind {
            Kind::Axis(_, ring) => (ring.normal, ring.delta(c, view, prev, p)),
            Kind::View => {
                let a = prev - self.center;
                let b = p - self.center;
                let angle = if a.length_sq() < 1. || b.length_sq() < 1. {
                    0.
                } else {
                    (a.y * b.x - a.x * b.y).atan2(a.dot(b))
                };
                (-c.forward(), angle)
            }
            Kind::Trackball => {
                let sphere = |p: Pos2| {
                    let v = (p - self.center) / RADIUS;
                    let d = v.length_sq();
                    // Continue onto a hyperbola so the drag stays smooth past the rim.
                    let z = if d <= 0.5 {
                        (1. - d).sqrt()
                    } else {
                        0.5 / d.sqrt()
                    };
                    (c.right() * v.x - c.up() * v.y - c.forward() * z).normalize()
                };
                let arc = Quat::from_rotation_arc(sphere(prev), sphere(p));
                self.spin = (Quat::IDENTITY.slerp(arc, speed) * self.spin).normalize();
                let (n, a) = self.spin.to_axis_angle();
                return (n, a.to_degrees());
            }
        };
        self.radians += angle * speed;
        (normal, self.radians.to_degrees())
    }
    pub fn change(&mut self, a: &mut App, view: Rect, p: Pos2, is_shift: bool, is_ctrl: bool) {
        let (normal, angle) = self.turn(a.s.camera, view, p, is_shift);
        a.begin_edit();
        self.degrees = a.rotate_selected(self.initial, normal, angle, is_ctrl);
    }
}
#[test]
fn view_turn_accumulates_across_seam_and_precision_only_scales_new_motion() {
    let c = camera::Camera {
        yaw: 0.6,
        pitch: -0.2,
        ..Default::default()
    };
    let mut r = Rotation::new(Kind::View, Vec3::ZERO, Pos2::ZERO, emath::pos2(85., 0.));
    for (x, y, expected) in [
        (0., -85., 90.),
        (-85., 0., 180.),
        (0., 85., 270.),
        (85., 0., 279.),
    ] {
        let (axis, angle) = r.turn(c, Rect::EVERYTHING, emath::pos2(x, y), expected == 279.);
        assert_eq!(axis, -c.forward());
        assert!((angle - expected).abs() < 0.001);
    }
}
#[test]
fn trackball_follows_the_camera_and_retraces() {
    let c = camera::Camera {
        yaw: 0.9,
        pitch: 0.4,
        ..Default::default()
    };
    let mut r = Rotation::new(Kind::Trackball, Vec3::ZERO, Pos2::ZERO, Pos2::ZERO);
    let (axis, angle) = r.turn(c, Rect::EVERYTHING, emath::pos2(RADIUS * 0.5, 0.), false);
    assert!(axis.abs_diff_eq(c.up(), 1e-5));
    assert!((angle - 30.).abs() < 1e-4);
    let (_, angle) = r.turn(c, Rect::EVERYTHING, Pos2::ZERO, false);
    assert!(angle.abs() < 1e-4);
}
