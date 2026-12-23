use anyhow::{Result, bail};
use raw_window_handle::{
    HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WaylandWindowHandle,
};
use std::ptr::NonNull;
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry,
        wl_subcompositor::WlSubcompositor, wl_subsurface::WlSubsurface, wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};

use wayland_client::protocol::{wl_pointer, wl_seat};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    },
    pointer_constraints::zv1::client::{
        zwp_locked_pointer_v1 as locked,
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1 as relative,
    },
};
#[derive(Default)]
struct Events {
    has_pointer: bool,
}
impl Dispatch<wl_seat::WlSeat, ()> for Events {
    fn event(
        state: &mut Self,
        _: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: wayland_client::WEnum::Value(caps),
        } = event
        {
            state.has_pointer = caps.contains(wl_seat::Capability::Pointer);
        }
    }
}
delegate_noop!(Events: ignore ZwpPointerConstraintsV1);
delegate_noop!(Events: ignore ZwpRelativePointerManagerV1);
delegate_noop!(Events: ignore WpCursorShapeManagerV1);
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Events {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Events: ignore WlCompositor);
delegate_noop!(Events: ignore WlSubcompositor);
delegate_noop!(Events: ignore WlSurface);
delegate_noop!(Events: ignore WlRegion);
delegate_noop!(Events: ignore WlSubsurface);
delegate_noop!(Events: ignore WpViewport);
delegate_noop!(Events: ignore WpViewporter);

pub struct Layer {
    parent: WlSurface,
    seat: Option<wl_seat::WlSeat>,
    constraints: Option<ZwpPointerConstraintsV1>,
    relative: Option<ZwpRelativePointerManagerV1>,
    cursors: Option<WpCursorShapeManagerV1>,
    events: Events,
    child: WlSurface,
    role: WlSubsurface,
    viewport: WpViewport,
    queue: EventQueue<Events>,
    connection: Connection,
}
impl Layer {
    pub fn attach(window: &gpui_kit::Window) -> Result<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle()?.as_raw() else {
            bail!("requires Wayland")
        };
        let RawWindowHandle::Wayland(handle) = HasWindowHandle::window_handle(window)?.as_raw()
        else {
            bail!("requires Wayland")
        };
        // GPUI owns the connection and parent. Only child objects are managed here.
        let connection = Connection::from_backend(unsafe {
            Backend::from_foreign_display(display.display.as_ptr().cast())
        });
        let id =
            unsafe { ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()) }?;
        let parent = WlSurface::from_id(&connection, id)?;
        let (globals, queue) = registry_queue_init::<Events>(&connection)?;
        let q = queue.handle();
        let compositor: WlCompositor = globals.bind(&q, 1..=4, ())?;
        let sub: WlSubcompositor = globals.bind(&q, 1..=1, ())?;
        let viewporter: WpViewporter = globals.bind(&q, 1..=1, ())?;
        let child = compositor.create_surface(&q, ());
        let role = sub.get_subsurface(&child, &parent, &q, ());
        role.place_below(&parent);
        role.set_desync();
        let region = compositor.create_region(&q, ());
        child.set_input_region(Some(&region));
        region.destroy();
        let viewport = viewporter.get_viewport(&child, &q, ());
        sub.destroy();
        viewporter.destroy();
        Ok(Self {
            parent,
            seat: globals.bind(&q, 5..=5, ()).ok(),
            constraints: globals.bind(&q, 1..=1, ()).ok(),
            relative: globals.bind(&q, 1..=1, ()).ok(),
            cursors: globals.bind(&q, 1..=1, ()).ok(),
            events: Events::default(),
            child,
            role,
            viewport,
            queue,
            connection,
        })
    }
    pub fn lock_pointer(&mut self, _: f32) -> Option<PointerLock> {
        self.queue.dispatch_pending(&mut self.events).ok()?;
        if !self.events.has_pointer {
            return None;
        }
        let constraints = self.constraints.as_ref()?;
        let relative = self.relative.as_ref()?;
        let queue = self.connection.new_event_queue::<Motion>();
        let q = queue.handle();
        let pointer = self.seat.as_ref()?.get_pointer(&q, ());
        let motion = relative.get_relative_pointer(&pointer, &q, ());
        let cursor = self
            .cursors
            .as_ref()
            .map(|c| c.get_pointer(&pointer, &q, ()));
        let lock =
            constraints.lock_pointer(&self.parent, &pointer, None, Lifetime::Oneshot, &q, ());
        let _ = self.connection.flush();
        Some(PointerLock {
            connection: self.connection.clone(),
            queue,
            pointer,
            motion,
            cursor,
            lock,
            state: Motion::default(),
            hidden: None,
        })
    }
    pub fn resize(&mut self, width: i32, height: i32) -> Result<()> {
        self.queue.dispatch_pending(&mut self.events)?;
        self.viewport.set_destination(width, height);
        self.connection.flush()?;
        Ok(())
    }
    pub fn surface(&self, instance: &wgpu::Instance) -> Result<wgpu::Surface<'static>> {
        let display = raw_window_handle::WaylandDisplayHandle::new(
            NonNull::new(self.connection.backend().display_ptr().cast()).unwrap(),
        );
        let window =
            WaylandWindowHandle::new(NonNull::new(self.child.id().as_ptr().cast()).unwrap());
        // The host joins the worker before dropping this layer or the GPUI connection.
        Ok(unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(display.into()),
                raw_window_handle: window.into(),
            })?
        })
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        if let Some(seat) = &self.seat {
            seat.release();
        }
        if let Some(m) = &self.relative {
            m.destroy();
        }
        if let Some(m) = &self.constraints {
            m.destroy();
        }
        if let Some(m) = &self.cursors {
            m.destroy();
        }
        self.viewport.destroy();
        self.role.destroy();
        self.child.destroy();
        let _ = self.connection.flush();
    }
}

pub fn capture_title() -> String {
    format!("Light Studio • Capture {}", std::process::id())
}

pub fn capture(path: &std::path::Path) -> Result<()> {
    use anyhow::Context;
    use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1 as Handle},
        ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1 as List},
    };
    #[derive(Default)]
    struct Windows {
        titles: std::collections::HashMap<ObjectId, String>,
        ids: std::collections::HashMap<ObjectId, String>,
    }
    impl Dispatch<List, ()> for Windows {
        fn event(
            _: &mut Self,
            _: &List,
            _: list::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
        wayland_client::event_created_child!(Windows, List, [
            list::EVT_TOPLEVEL_OPCODE => (Handle, ())
        ]);
    }
    impl Dispatch<Handle, ()> for Windows {
        fn event(
            state: &mut Self,
            win: &Handle,
            event: handle::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                handle::Event::Title { title } => {
                    state.titles.insert(win.id(), title);
                }
                handle::Event::Identifier { identifier } => {
                    state.ids.insert(win.id(), identifier);
                }
                handle::Event::Closed => {
                    state.ids.remove(&win.id());
                }
                _ => {}
            }
        }
    }
    let connection = Connection::connect_to_env()?;
    let (globals, _) = registry_queue_init::<Events>(&connection)?;
    let mut queue = connection.new_event_queue::<Windows>();
    let mut windows = Windows::default();
    let _list: List = globals
        .bind(&queue.handle(), 1..=1, ())
        .context("This compositor cannot list individual windows")?;
    queue.roundtrip(&mut windows)?;
    let title = capture_title();
    let mut matches = windows
        .titles
        .iter()
        .filter(|(_, t)| **t == title)
        .filter_map(|(id, _)| windows.ids.get(id));
    let id = matches
        .next()
        .context("Cannot identify the Light Studio window")?;
    anyhow::ensure!(matches.next().is_none(), "More than one matching window");
    let output = std::process::Command::new("grim")
        .arg("-T")
        .arg(id)
        .arg("-")
        .output()
        .context("Install grim 1.5 or later for --capture")?;
    anyhow::ensure!(
        output.status.success(),
        "Cannot capture the window: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    image::load_from_memory(&output.stdout)?
        .to_rgb8()
        .save(path)?;
    Ok(())
}

#[derive(Default)]
struct Motion {
    is_locked: bool,
    enter_serial: Option<u32>,
    delta: emath::Vec2,
}
delegate_noop!(Motion: ignore WpCursorShapeDeviceV1);
impl Dispatch<wl_pointer::WlPointer, ()> for Motion {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_pointer::Event::Enter { serial, .. } => s.enter_serial = Some(serial),
            wl_pointer::Event::Leave { .. } => s.enter_serial = None,
            _ => {}
        }
    }
}
impl Dispatch<locked::ZwpLockedPointerV1, ()> for Motion {
    fn event(
        s: &mut Self,
        _: &locked::ZwpLockedPointerV1,
        e: locked::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.is_locked = matches!(e, locked::Event::Locked);
    }
}
impl Dispatch<relative::ZwpRelativePointerV1, ()> for Motion {
    fn event(
        s: &mut Self,
        _: &relative::ZwpRelativePointerV1,
        e: relative::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if s.is_locked
            && let relative::Event::RelativeMotion { dx, dy, .. } = e
        {
            s.delta += emath::vec2(dx as f32, dy as f32);
        }
    }
}
pub struct PointerLock {
    connection: Connection,
    queue: EventQueue<Motion>,
    pointer: wl_pointer::WlPointer,
    motion: relative::ZwpRelativePointerV1,
    cursor: Option<WpCursorShapeDeviceV1>,
    lock: locked::ZwpLockedPointerV1,
    state: Motion,
    hidden: Option<u32>,
}
impl PointerLock {
    pub fn is_locked(&self) -> bool {
        self.state.is_locked
    }
    pub fn delta(&mut self) -> emath::Vec2 {
        // GPUI reads the shared display. Dispatch only our queue without blocking its event loop.
        if self.queue.dispatch_pending(&mut self.state).is_err() {
            return emath::Vec2::ZERO;
        }
        if self.state.is_locked
            && self.cursor.is_some()
            && self.hidden.is_none()
            && let Some(serial) = self.state.enter_serial
        {
            self.pointer.set_cursor(serial, None, 0, 0);
            self.hidden = Some(serial);
            let _ = self.connection.flush();
        }
        std::mem::take(&mut self.state.delta)
    }
}
impl Drop for PointerLock {
    fn drop(&mut self) {
        self.lock.destroy();
        if let Some(cursor) = &self.cursor {
            if let Some(serial) = self.hidden {
                cursor.set_shape(serial, Shape::Default);
            }
            cursor.destroy();
        }
        self.motion.destroy();
        self.pointer.release();
        let _ = self.connection.flush();
    }
}
