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

thread_local! {
    static HAND_CURSOR:std::cell::Cell<Option<(HWND,HCURSOR)>> = const{std::cell::Cell::new(None)};
}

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

    /// Measure physical mouse travel and return the pointer to a fixed client position.
    pub fn relative_pointer(&self, x: i32, y: i32) -> Result<(i32, i32), String> {
        let mut anchor = POINT { x, y };
        let mut cursor = POINT::default();
        #[allow(unsafe_code)]
        // SAFETY: Both points are writable and the focused client owns pointer capture.
        unsafe {
            Gdi::ClientToScreen(self.handle, &mut anchor)
                .ok()
                .map_err(|e| format!("Locate game viewport: {e}"))?;
            GetCursorPos(&mut cursor).map_err(|e| format!("Read game cursor: {e}"))?;
            if cursor.x != anchor.x || cursor.y != anchor.y {
                SetCursorPos(anchor.x, anchor.y)
                    .map_err(|e| format!("Recenter game cursor: {e}"))?;
            }
        }
        Ok((cursor.x - anchor.x, cursor.y - anchor.y))
    }

    /// Balance one thread-local cursor visibility change for a captured game viewport.
    pub fn show_cursor(&self, visible: bool) {
        #[allow(unsafe_code)]
        // SAFETY: Only the calling GUI thread's display count changes.
        unsafe {
            ShowCursor(visible);
        }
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
        Self::create_client(width, height, title, true)
    }

    /// Avoid desktop tracking constraints for a fixed-size automation surface.
    pub(super) fn create_client(
        width: i32,
        height: i32,
        title: &str,
        resizable: bool,
    ) -> Result<Self, String> {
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
                if resizable {
                    WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU
                } else {
                    WS_POPUP
                },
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

    /// Query the placement used by the native frame and Slate.
    pub fn is_maximized(&self) -> bool {
        #[allow(unsafe_code)]
        // SAFETY: The handle remains live while its state is queried.
        unsafe { IsZoomed(self.handle) }.as_bool()
    }

    /// Toggle the native maximize state.
    pub fn maximize(&self) {
        self.show(if self.is_maximized() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        });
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EWindowZone {
    TopLeftBorder,
    TopBorder,
    TopRightBorder,
    LeftBorder,
    ClientArea,
    RightBorder,
    BottomLeftBorder,
    BottomBorder,
    BottomRightBorder,
}

impl EWindowZone {
    /// Classify physical client pixels using the DPI-scaled SWindow resize border.
    pub fn at(size: [i32; 2], point: [i32; 2], dpi: u32, maximized: bool) -> Self {
        let [x, y] = point;
        let [w, h] = size;
        if maximized || !(0..w).contains(&x) || !(0..h).contains(&y) {
            return Self::ClientArea;
        }
        let border = (5. * dpi as f64 / 96.).round() as i32;
        if x >= border && y >= border && x < w - border && y < h - border {
            return Self::ClientArea;
        }
        let axis = |p: i32, n: i32| {
            if p < border + 5 {
                0
            } else if p >= n - border - 5 {
                2
            } else {
                1
            }
        };
        [
            [Self::TopLeftBorder, Self::TopBorder, Self::TopRightBorder],
            [Self::LeftBorder, Self::ClientArea, Self::RightBorder],
            [
                Self::BottomLeftBorder,
                Self::BottomBorder,
                Self::BottomRightBorder,
            ],
        ][axis(y, h)][axis(x, w)]
    }

    /// Return the native resize handle so DefWindowProc owns cursor and drag behavior.
    fn hit(self) -> LRESULT {
        LRESULT(match self {
            Self::TopLeftBorder => HTTOPLEFT,
            Self::TopBorder => HTTOP,
            Self::TopRightBorder => HTTOPRIGHT,
            Self::LeftBorder => HTLEFT,
            Self::ClientArea => HTCLIENT,
            Self::RightBorder => HTRIGHT,
            Self::BottomLeftBorder => HTBOTTOMLEFT,
            Self::BottomBorder => HTBOTTOM,
            Self::BottomRightBorder => HTBOTTOMRIGHT,
        } as isize)
    }
}

impl FWindowsWindow {
    /// Keep client cursor changes local to the owning UI thread and its active game window.
    pub fn set_hand_cursor(&self, requested: bool) -> Result<(), String> {
        let active = HAND_CURSOR
            .get()
            .is_some_and(|(owner, _)| owner == self.handle);
        let hand = requested && self.focused();
        if active == hand {
            return Ok(());
        }
        #[allow(unsafe_code)]
        // SAFETY: Both shared system cursors outlive the thread and the point stays writable.
        unsafe {
            let cursor = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW })
                .map_err(|e| format!("Load gameplay cursor: {e}"))?;
            let mut point = POINT::default();
            GetCursorPos(&mut point).map_err(|e| format!("Query pointer window: {e}"))?;
            HAND_CURSOR.set(hand.then_some((self.handle, cursor)));
            if WindowFromPoint(point) == self.handle {
                SetCursor(cursor);
            }
        }
        Ok(())
    }

    /// Resolve signed desktop positions on monitors on either side of the primary.
    fn hit_test(&self, data: LPARAM) -> Result<LRESULT, String> {
        let (x, y) = self
            .screen_to_client(data.0 as i16 as i32, (data.0 >> 16) as i16 as i32)
            .map_err(|e| format!("Hit test coordinates: {e}"))?;
        let (w, h) = self.size().map_err(|e| format!("Hit test extent: {e}"))?;
        let maximized = self.is_maximized();
        Ok(EWindowZone::at([w as i32, h as i32], [x, y], self.dpi(), maximized).hit())
    }

    /// Remove maximized frame overhang while retaining taskbars and secondary monitor origins.
    fn maximized_client(&self, outer: RECT) -> RECT {
        let mut info = Gdi::MONITORINFO {
            cbSize: std::mem::size_of::<Gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Both rectangles and the initialized monitor descriptor are live for these calls.
        unsafe {
            let monitor = Gdi::MonitorFromRect(&outer, Gdi::MONITOR_DEFAULTTONEAREST);
            if Gdi::GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                return RECT {
                    left: outer.left.max(work.left),
                    top: outer.top.max(work.top),
                    right: outer.right.min(work.right),
                    bottom: outer.bottom.min(work.bottom),
                };
            }
            let dpi = self.dpi();
            let pad = HiDpi::GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            let x = pad + HiDpi::GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi);
            let y = pad + HiDpi::GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi);
            RECT {
                left: outer.left + x,
                top: outer.top + y,
                right: outer.right - x,
                bottom: outer.bottom - y,
            }
        }
    }
}

/// Delegate platform messages and terminate the loop when the window closes.
extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    #[allow(unsafe_code)]
    // SAFETY: The OS supplied all parameters and the callback never retains them.
    unsafe {
        match msg {
            WM_SETCURSOR
                if (l.0 & 0xffff) as u32 == HTCLIENT
                    && HAND_CURSOR.get().is_some_and(|(owner, _)| owner == hwnd) =>
            {
                if let Some((_, cursor)) = HAND_CURSOR.get() {
                    SetCursor(cursor);
                }
                LRESULT(1)
            }
            WM_NCCALCSIZE if w.0 != 0 && l.0 != 0 => {
                if IsZoomed(hwnd).as_bool() {
                    // SAFETY: Nonzero wParam supplies a writable NCCALCSIZE_PARAMS for this call.
                    let params = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                    let adjusted = FWindowsWindow { handle: hwnd }.maximized_client(params.rgrc[0]);
                    params.rgrc[0] = adjusted;
                    params.rgrc[1] = adjusted;
                    return LRESULT(WVR_VALIDRECTS as isize);
                }
                LRESULT(0)
            }
            WM_NCCALCSIZE => LRESULT(0),
            WM_NCHITTEST => match (FWindowsWindow { handle: hwnd }).hit_test(l) {
                Ok(zone) => zone,
                Err(error) => {
                    tracing::warn!(%error,"Window hit test failed");
                    DefWindowProcW(hwnd, msg, w, l)
                }
            },
            WM_GETMINMAXINFO if l.0 != 0 => {
                // SAFETY: WM_GETMINMAXINFO supplies writable tracking limits during dispatch.
                let limits = &mut *(l.0 as *mut MINMAXINFO);
                let dpi = HiDpi::GetDpiForWindow(hwnd).max(96) as i32;
                let scale = |size: i32| (size * dpi + 48) / 96;
                limits.ptMinTrackSize.x = limits.ptMinTrackSize.x.max(scale(900));
                limits.ptMinTrackSize.y = limits.ptMinTrackSize.y.max(scale(640));
                LRESULT(0)
            }
            WM_DPICHANGED if l.0 != 0 => {
                // SAFETY: The suggested window bounds are valid until this message returns.
                let bounds = *(l.0 as *const RECT);
                if let Err(error) = SetWindowPos(
                    hwnd,
                    None,
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                ) {
                    tracing::error!(%error,"Apply suggested DPI bounds failed");
                }
                LRESULT(0)
            }
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                super::ModalPaint::set_sizing(hwnd, msg == WM_ENTERSIZEMOVE);
                if msg == WM_EXITSIZEMOVE
                    && let Err(error) = (FWindowsWindow { handle: hwnd }).invalidate()
                {
                    tracing::error!(%error,"Refresh final window extent failed");
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_SIZE if w.0 != SIZE_MINIMIZED as usize => {
                if let Err(error) = (FWindowsWindow { handle: hwnd }).invalidate() {
                    tracing::error!(%error,"Invalidate resized client failed");
                } else if super::ModalPaint::sizing(hwnd) && !Gdi::UpdateWindow(hwnd).as_bool() {
                    tracing::warn!("Synchronous resize paint failed");
                }
                DefWindowProcW(hwnd, msg, w, l)
            }
            WM_PAINT => {
                let result = DefWindowProcW(hwnd, msg, w, l);
                super::ModalPaint::paint(hwnd);
                result
            }
            WM_DESTROY => {
                if HAND_CURSOR.get().is_some_and(|(owner, _)| owner == hwnd) {
                    HAND_CURSOR.set(None)
                }
                super::ModalPaint::set_sizing(hwnd, false);
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                // Sent focus messages bypass GetMessage and must be queued for the editor.
                if let Err(error) = PostMessageW(hwnd, super::FOCUS_LOST, WPARAM(0), LPARAM(0)) {
                    tracing::error!(%error,"Queue keyboard focus loss failed");
                }
                DefWindowProcW(hwnd, msg, w, l)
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
