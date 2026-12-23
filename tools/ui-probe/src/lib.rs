use std::time::Instant;

#[derive(Default)]
pub struct Probe {
    n: usize,
    last: Option<Instant>,
    intervals: Vec<f64>,
    costs: Vec<f64>,
}

impl Probe {
    pub fn draw(&mut self, mut rect: impl FnMut(f32, f32, f32, f32, u32)) {
        let now = Instant::now();
        let n = self.n;
        self.n += 1;
        if n >= 60 {
            self.intervals
                .push((now - self.last.unwrap()).as_secs_f64() * 1000.);
        }
        self.last = Some(now);
        rect(0., 0., 960., 540., 0x121417);
        for i in 0..3600 {
            let x = (i % 80) as f32;
            let y = (i / 80) as f32;
            let v = (120. - ((x - 40. - 20. * (n as f32 * 0.03).sin()).hypot(y - 22.) * 4.))
                .max(12.) as u32;
            rect(x * 12., y * 12., 12., 12., v * 0x010101);
        }
        for x in [12., 708.] {
            rect(x, 12., 240., 516., 0x232327);
            for j in 0..20 {
                let y = 25. + j as f32 * 25.;
                rect(x + 10., y, 220., 15., 0x17171a);
                rect(x + 10., y, 20. + ((n + j * 17) % 190) as f32, 15., 0xffbc60);
            }
        }
        if n >= 60 {
            self.costs.push(now.elapsed().as_secs_f64() * 1000.);
        }
        if n == 359 {
            if let Some(flag) = std::env::var_os("UI_PROBE_KEEP_RUNNING") {
                if std::path::Path::new(&flag).exists() {
                    *self = Self::default();
                    return;
                }
            }
            for (name, list) in [
                ("interval", &mut self.intervals),
                ("encode", &mut self.costs),
            ] {
                list.sort_by(f64::total_cmp);
                println!(
                    "{name} ms mean={:.4} median={:.4} p95={:.4}",
                    list.iter().sum::<f64>() / 300.,
                    list[149],
                    list[284]
                );
            }
            std::process::exit(0);
        }
    }
}
