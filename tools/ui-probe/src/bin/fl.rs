use floem::{Application, ViewId, context::PaintCx, kurbo::Rect, prelude::*, window::WindowConfig};
use floem_renderer::Renderer;
struct Bench(ViewId, ui_probe::Probe);
impl View for Bench {
    fn id(&self) -> ViewId {
        self.0
    }
    fn paint(&mut self, cx: &mut PaintCx) {
        self.1.draw(|x, y, w, h, c| {
            cx.fill(
                &Rect::new(x as f64, y as f64, (x + w) as f64, (y + h) as f64),
                &Color::rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8),
                0.,
            )
        });
        let id = self.0;
        floem::action::exec_after(std::time::Duration::ZERO, move |_| id.request_paint());
    }
}
fn main() {
    Application::new()
        .window(
            |_| Bench(ViewId::new(), Default::default()).style(|s| s.size_full()),
            Some(WindowConfig::default().size((960., 540.))),
        )
        .run();
}
