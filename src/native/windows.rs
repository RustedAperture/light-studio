use anyhow::Result;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

pub struct Layer {
    window: raw_window_handle::RawWindowHandle,
    display: raw_window_handle::RawDisplayHandle,
}
impl Layer {
    pub fn attach(window: &gpui_kit::Window) -> Result<Self> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GWLP_HINSTANCE, GetWindowLongPtrW};

        let mut raw = HasWindowHandle::window_handle(window)?.as_raw();
        // GPUI can omit the instance handle required by Vulkan for this HWND.
        if let raw_window_handle::RawWindowHandle::Win32(handle) = &mut raw
            && handle.hinstance.is_none()
        {
            // The borrowed GPUI window owns this live HWND throughout attachment.
            let instance = unsafe { GetWindowLongPtrW(handle.hwnd.get() as HWND, GWLP_HINSTANCE) };
            handle.hinstance = std::num::NonZeroIsize::new(instance);
        }
        Ok(Self {
            window: raw,
            display: window.display_handle()?.as_raw(),
        })
    }
    pub fn resize(&mut self, _: i32, _: i32) -> Result<()> {
        Ok(())
    }
    pub fn surface(&self, instance: &wgpu::Instance) -> Result<wgpu::Surface<'static>> {
        // GPUI's DirectComposition visual sits above the HWND's own swapchain.
        // The window close handler joins the Vulkan worker before the HWND is destroyed.
        Ok(unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(self.display),
                raw_window_handle: self.window,
            })?
        })
    }
}

pub fn capture_title() -> String {
    format!("Light Studio • Capture {}", std::process::id())
}

pub fn capture(path: &std::path::Path) -> Result<()> {
    use anyhow::ensure;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::*,
        Storage::Xps::{PW_CLIENTONLY, PrintWindow},
        UI::WindowsAndMessaging::{
            FindWindowW, GetClientRect, GetWindowThreadProcessId, PW_RENDERFULLCONTENT,
        },
    };
    let title: Vec<_> = capture_title().encode_utf16().chain([0]).collect();
    // Capture just this process's client area, even if another window is on top.
    let (width, height, mut bytes) = unsafe {
        let hwnd = FindWindowW(null(), title.as_ptr());
        let mut pid = 0;
        let mut rect = RECT::default();
        ensure!(
            !hwnd.is_null()
                && GetWindowThreadProcessId(hwnd, &mut pid) != 0
                && pid == std::process::id()
                && GetClientRect(hwnd, &mut rect) != 0,
            "Cannot identify Light Studio's window"
        );
        let (width, height) = (rect.right, rect.bottom);
        ensure!(width > 0 && height > 0, "Empty window");
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        ensure!(!dc.is_null(), "Cannot create capture context");
        let mut data = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        let mut bytes = Vec::new();
        if !bitmap.is_null() {
            let previous = SelectObject(dc, bitmap);
            if !previous.is_null()
                && !data.is_null()
                && PrintWindow(hwnd, dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0
                && GdiFlush() != 0
            {
                // A top-down 32-bit DIB has four bytes per pixel and no row padding.
                bytes = std::slice::from_raw_parts(
                    data.cast::<u8>(),
                    width as usize * height as usize * 4,
                )
                .to_vec();
            }
            SelectObject(dc, previous);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        (width as u32, height as u32, bytes)
    };
    ensure!(
        bytes.chunks_exact(4).any(|p| p[..3] != [0, 0, 0]),
        "Window capture returned no image"
    );
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    image::save_buffer(path, &bytes, width, height, image::ColorType::Rgba8)?;
    Ok(())
}

use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        GetClientRect, GetCursorPos, GetForegroundWindow, SetCursorPos, ShowCursor,
    },
};

pub struct PointerLock {
    hwnd: HWND,
    origin: POINT,
    centre: POINT,
    scale: f32,
}
impl Layer {
    pub fn lock_pointer(&mut self, scale: f32) -> Option<PointerLock> {
        let raw_window_handle::RawWindowHandle::Win32(handle) = self.window else {
            return None;
        };
        let hwnd = handle.hwnd.get() as HWND;
        let mut origin = POINT::default();
        let mut rect = RECT::default();
        // GPUI captures the mouse on button-down. Recenter in screen pixels while it owns the drag.
        unsafe {
            if GetForegroundWindow() != hwnd
                || GetClientRect(hwnd, &mut rect) == 0
                || GetCursorPos(&mut origin) == 0
            {
                return None;
            }
            let mut centre = POINT {
                x: rect.right / 2,
                y: rect.bottom / 2,
            };
            if ClientToScreen(hwnd, &mut centre) == 0 || SetCursorPos(centre.x, centre.y) == 0 {
                return None;
            }
            ShowCursor(0);
            Some(PointerLock {
                hwnd,
                origin,
                centre,
                scale,
            })
        }
    }
}
impl PointerLock {
    pub fn is_locked(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }
    pub fn delta(&mut self) -> emath::Vec2 {
        let mut p = POINT::default();
        if !self.is_locked() || unsafe { GetCursorPos(&mut p) } == 0 {
            return emath::Vec2::ZERO;
        }
        let delta = emath::vec2((p.x - self.centre.x) as f32, (p.y - self.centre.y) as f32);
        if delta != emath::Vec2::ZERO && unsafe { SetCursorPos(self.centre.x, self.centre.y) } == 0
        {
            return emath::Vec2::ZERO;
        }
        delta / self.scale
    }
}
impl Drop for PointerLock {
    fn drop(&mut self) {
        unsafe {
            if self.is_locked() {
                SetCursorPos(self.origin.x, self.origin.y);
            }
            ShowCursor(1);
        }
    }
}
