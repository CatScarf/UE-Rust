use windows::Win32::UI::Input::KeyboardAndMouse;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi, WindowsAndMessaging::*},
    },
    core::w,
};

pub struct FWindowsWindow {
    handle: HWND,
}

impl FWindowsWindow {
    /// Map a wheel message's signed screen coordinates to client pixels.
    pub fn screen_to_client(&self, x: i32, y: i32) -> Result<(i32, i32), String> {
        let mut point = POINT { x, y };
        #[allow(unsafe_code)]
        // SAFETY: The current thread owns the live HWND and the point stays writable for this call.
        unsafe { Gdi::ScreenToClient(self.handle, &mut point) }
            .ok()
            .map_err(|e| format!("Map desktop point ({x}, {y}) to the window: {e}"))?;
        Ok((point.x, point.y))
    }

    /// Query the desktop session of the calling application.
    pub fn is_remote_session(&self) -> bool {
        #[allow(unsafe_code)]
        // SAFETY: SM_REMOTESESSION is a scalar metric with no pointer arguments.
        unsafe {
            GetSystemMetrics(SM_REMOTESESSION) != 0
        }
    }

    /// Register an application-owned Win32 class and open its physical client area.
    pub fn create(width: i32, height: i32, title: &str) -> Result<Self, String> {
        let caption = windows::core::HSTRING::from(title);
        #[allow(unsafe_code)]
        // SAFETY: The class name and callback are static and the window stays on this UI thread.
        unsafe {
            let instance =
                GetModuleHandleW(None).map_err(|e| format!("Failed to find module: {e}"))?;
            let class = WNDCLASSW {
                style: CS_DBLCLKS,
                hInstance: instance.into(),
                lpszClassName: w!("UERustEditor"),
                lpfnWndProc: Some(window_proc),
                hCursor: LoadCursorW(None, IDC_ARROW)
                    .map_err(|e| format!("Cursor load failed: {e}"))?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(format!(
                    "Window registration failed: {}",
                    windows::core::Error::from_win32()
                ));
            }
            let handle = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                &caption,
                WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
                0,
                0,
                width,
                height,
                None,
                None,
                class.hInstance,
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
            let window = Self { handle };
            window.show(SW_SHOW);
            Ok(window)
        }
    }

    /// Return the live client handle for native swap-chain creation.
    pub fn handle(&self) -> HWND {
        self.handle
    }

    /// Read the current physical client extent.
    pub fn size(&self) -> Result<(u32, u32), String> {
        let mut rect = RECT::default();
        #[allow(unsafe_code)]
        // SAFETY: The output points to a live RECT and the handle belongs to this window.
        unsafe { GetClientRect(self.handle, &mut rect) }
            .map_err(|e| format!("Failed to query client bounds: {e}"))?;
        Ok((rect.right as u32, rect.bottom as u32))
    }

    /// Query the window-specific Windows DPI.
    pub fn dpi(&self) -> u32 {
        #[allow(unsafe_code)]
        // SAFETY: The window is owned by this UI thread.
        unsafe {
            HiDpi::GetDpiForWindow(self.handle)
        }
    }

    /// Change the visible state, ignoring the previous visibility flag.
    pub fn show(&self, cmd: SHOW_WINDOW_CMD) {
        #[allow(unsafe_code)]
        // SAFETY: The window is live and the command is a Win32 visibility enum.
        unsafe {
            let _previous = ShowWindow(self.handle, cmd);
        }
    }

    /// Toggle the native maximize state.
    pub fn maximize(&self) {
        #[allow(unsafe_code)]
        // SAFETY: The handle remains live while its state is queried.
        let maximized = unsafe { IsZoomed(self.handle) }.as_bool();
        self.show(if maximized { SW_RESTORE } else { SW_MAXIMIZE });
    }

    /// Minimize to the taskbar.
    pub fn minimize(&self) {
        self.show(SW_MINIMIZE);
    }

    /// Route mouse events outside the client area to the active drag.
    pub fn capture(&self) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: The window is live on its owning message thread.
        unsafe {
            let _previous = KeyboardAndMouse::SetCapture(self.handle);
        }
        if self.has_capture() {
            Ok(())
        } else {
            Err("Windows declined mouse capture".into())
        }
    }

    /// Check keyboard ownership during captured pointer navigation.
    pub fn focused(&self) -> bool {
        #[allow(unsafe_code)]
        // SAFETY: GetFocus reads the calling thread's focus handle without borrowing memory.
        let focused = unsafe { KeyboardAndMouse::GetFocus() };
        focused == self.handle
    }

    /// Test capture ownership before delivering a drag or releasing it.
    pub fn has_capture(&self) -> bool {
        #[allow(unsafe_code)]
        // SAFETY: GetCapture only reads the calling thread's capture handle.
        let current = unsafe { KeyboardAndMouse::GetCapture() };
        current == self.handle
    }

    /// Release the mouse without affecting a different foreground control.
    pub fn release_capture(&self) -> Result<(), String> {
        if !self.has_capture() {
            return Ok(());
        }
        #[allow(unsafe_code)]
        // SAFETY: This thread owns the active capture and passes no pointers.
        unsafe { KeyboardAndMouse::ReleaseCapture() }
            .map_err(|e| format!("Failed to release pointer: {e}"))
    }

    /// Enter the system caption drag loop.
    pub fn drag(&self) {
        #[allow(unsafe_code)]
        // SAFETY: SC_MOVE carries integer flags only and targets our window synchronously.
        unsafe {
            SendMessageW(
                self.handle,
                WM_SYSCOMMAND,
                WPARAM((SC_MOVE | 2) as usize),
                LPARAM(0),
            );
        }
    }

    /// Coalesce redraw requests through the Win32 update region.
    pub fn invalidate(&self) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: No rectangle pointer is passed for whole-window invalidation.
        unsafe { Gdi::InvalidateRect(self.handle, None, false) }
            .ok()
            .map_err(|e| format!("Redraw request failed: {e}"))
    }
}

/// Delegate platform messages and terminate the loop when the window closes.
extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    #[allow(unsafe_code)]
    // SAFETY: The OS supplied all parameters and the callback never retains them.
    unsafe {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_SETFOCUS => {
                if let Err(error) = (FWindowsWindow { handle: hwnd }).invalidate() {
                    tracing::error!(%error,"Failed to restart focused viewport");
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
