use gpui::{prelude::*, *};
struct Bench(std::rc::Rc<std::cell::RefCell<ui_probe::Probe>>);
impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.0.clone();
        canvas(
            |_, _, _| (),
            move |_, _, win, _| {
                p.borrow_mut().draw(|x, y, w, h, c| {
                    win.paint_quad(fill(
                        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
                        rgb(c),
                    ))
                });
                win.request_animation_frame();
            },
        )
        .size_full()
    }
}
fn main() {
    gpui_platform::application().run(|cx| {
        let bounds = Bounds::centered(None, size(px(960.), px(540.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Bench(Default::default())),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
