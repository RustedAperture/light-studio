use std::f64::consts::PI;

pub(super) fn fresnel(c: f64, eta: f64) -> f64 {
    if eta == 1. {
        return 0.;
    }
    let sin_t = eta * (1. - c * c).max(0.).sqrt();
    if sin_t >= 1. {
        return 1.;
    }
    if c >= 1. {
        return ((1. - eta) / (1. + eta)).powi(2);
    }
    let i = c.acos();
    let t = sin_t.asin();
    0.5 * (((i - t).sin() / (i + t).sin()).powi(2) + ((i - t).tan() / (i + t).tan()).powi(2))
}

// Integrate the full GGX normal distribution, independently of the shader's
// visible-normal sampling. tan(theta_m) = alpha tan(u) gives density sin(2u).
pub fn integrate(rough: f64, angle: f64, eta: f64, res: usize) -> [f64; 4] {
    let (vx, vz) = angle.to_radians().sin_cos();
    let is_mirror = eta == 0.;
    if rough == 0. || eta == 1. {
        let f = if is_mirror { 1. } else { fresnel(vz, eta) };
        let t = (1. - eta * eta * vx * vx).max(0.).sqrt();
        return [
            f,
            1. - f,
            if vz < 0.5 { f } else { 0. },
            if t < 0.5 { 1. - f } else { 0. },
        ];
    }
    let alpha = rough * rough;
    let smith = |z: f64| 2. / (1. + (1. + alpha * alpha * (1. / (z * z) - 1.)).sqrt());
    let mut total = [0.; 4];
    let du = PI / (2. * res as f64);
    let azimuths: Vec<_> = (0..res)
        .map(|j| ((j as f64 + 0.5) * 2. * du).cos())
        .collect();
    for i in 0..res {
        let u = (i as f64 + 0.5) * du;
        let (mx, mz) = (alpha * u.tan()).atan().sin_cos();
        let w = (2. * u).sin() * du * smith(vz) / (vz * mz * res as f64);
        for x in &azimuths {
            let c = vz * mz + vx * mx * x;
            if c <= 0. {
                continue;
            }
            let f = if is_mirror { 1. } else { fresnel(c, eta) };
            let r = 2. * c * mz - vz;
            if r > 0. {
                let flux = w * c * f * smith(r);
                total[0] += flux;
                if r < 0.5 {
                    total[2] += flux;
                }
            }
            if f < 1. {
                let t = eta * vz + ((1. - eta * eta * (1. - c * c)).sqrt() - eta * c) * mz;
                if t > 0. {
                    let flux = w * c * (1. - f) * smith(t);
                    total[1] += flux;
                    if t < 0.5 {
                        total[3] += flux;
                    }
                }
            }
        }
    }
    total
}

#[test]
fn smooth_interfaces() {
    for (angle, eta, f) in [
        (0., 2. / 3., 0.04),
        (45., 1.5, 1.),
        (80., 1., 0.),
        (80., 0., 1.),
    ] {
        let [r, t, ..] = integrate(0., angle, eta, 1);
        assert!((r - f).abs() < 1e-12 && (r + t - 1.).abs() < 1e-12);
    }
    let [r, t, ..] = integrate(0., 0., 2. / 3., 1);
    assert!((t * t - 0.9216).abs() < 1e-12);
    assert!((t * t / (1. - r * r) - 0.96 / 1.04).abs() < 1e-12);
}

#[test]
fn unit_roughness_mirror_at_normal_incidence() {
    let [r, t, ..] = integrate(1., 0., 0., 512);
    assert!((r - (1. - 2_f64.ln())).abs() < 1e-5);
    assert_eq!(t, 0.);
}
