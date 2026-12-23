use eframe::egui::*;
struct Bench(ui_probe::Probe);
impl eframe::App for Bench {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.0.draw(|x, y, w, h, c| {
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(x, y), vec2(w, h)),
                0.,
                Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8),
            );
        });
        ui.ctx().request_repaint();
    }
}
fn main() {
    eframe::run_native(
        "egui",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default().with_inner_size([960., 540.]),
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(Bench(Default::default())))),
    )
    .unwrap();
}
