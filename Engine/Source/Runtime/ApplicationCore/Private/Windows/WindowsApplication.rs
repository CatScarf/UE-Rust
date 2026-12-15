#[path = "WindowsMessageInputDevice.rs"]
mod message_input;
#[path = "WindowsPlatformApplicationMisc.rs"]
mod misc;
#[path = "WindowsWindow.rs"]
mod native;
pub use message_input::FRawMouseInput;
pub use native::{EWindowZone, FWindowsWindow};
use windows::Win32::UI::{HiDpi, WindowsAndMessaging::*};

#[derive(Clone, Copy)]
pub struct FModifierKeysState {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
}

impl FModifierKeysState {
    /// Decode the modifier flags recorded with the Win32 mouse message.
    pub fn from_mouse_flags(flags: usize) -> Self {
        const MK_SHIFT: usize = 0x0004;
        const MK_CONTROL: usize = 0x0008;
        Self {
            shift: flags & MK_SHIFT != 0,
            control: flags & MK_CONTROL != 0,
            alt: false,
        }
    }
}

pub enum Event {
    Paint,
    Pointer(i32, i32),
    RawMouse(FRawMouseInput),
    PointerLeave,
    DoubleClick(i32, i32, FModifierKeysState),
    Button(bool, i32, i32, FModifierKeysState),
    RightButton(bool, i32, i32),
    MiddleButton(bool, i32, i32),
    KeyUp(usize),
    Wheel(f32, i32, i32, FModifierKeysState),
    Key(usize),
    Character(char),
    ControlKey(usize),
    AltKey(usize),
    ShiftNavigation(usize),
    ShiftKey(usize),
    ToggleDrawer,
    Blur,
}

const FOCUS_LOST: u32 = WM_APP + 1;
use std::cell::Cell;
use windows::Win32::Foundation::HWND;

thread_local! {
    static SIZE_LOOP:Cell<Option<HWND>>=const{Cell::new(None)};
    static OS_PAINT:Cell<*mut ()>=const{Cell::new(std::ptr::null_mut())};
}

struct ModalPaint<'a> {
    window: HWND,
    handler: &'a mut dyn FnMut(Event) -> Result<bool, String>,
    result: Result<bool, String>,
}

struct PaintScope(*mut ());

impl Drop for PaintScope {
    /// Unpublish the stack callback before DispatchMessage's caller can use the handler again.
    fn drop(&mut self) {
        OS_PAINT.set(self.0)
    }
}

impl ModalPaint<'_> {
    /// Track native move and resize loops on their owning UI thread.
    fn set_sizing(hwnd: HWND, sizing: bool) {
        SIZE_LOOP.set(sizing.then_some(hwnd));
    }

    /// Determine whether the system is currently driving a move or resize operation.
    fn sizing(hwnd: HWND) -> bool {
        SIZE_LOOP.get() == Some(hwnd)
    }

    /// Permit direct OS paint delivery while Win32 temporarily owns the message pump.
    fn dispatch(
        window: HWND,
        msg: &MSG,
        handler: &mut dyn FnMut(Event) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let mut scope = ModalPaint {
            window,
            handler,
            result: Ok(true),
        };
        let callback = if msg.message == WM_PAINT {
            std::ptr::null_mut()
        } else {
            std::ptr::from_mut(&mut scope).cast()
        };
        let guard = PaintScope(OS_PAINT.replace(callback));
        #[allow(unsafe_code)]
        // SAFETY: The owning thread dispatches an unchanged MSG with the stack callback in scope.
        unsafe {
            let _translated = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
        drop(guard);
        scope.result
    }

    /// Suppress nested renderer entry and return handler failures to the outer pump.
    fn paint(hwnd: HWND) {
        if !Self::sizing(hwnd) {
            return;
        }
        let raw = OS_PAINT.take();
        if raw.is_null() {
            return;
        }
        let _guard = PaintScope(raw);
        #[allow(unsafe_code)]
        // SAFETY: Dispatch installed this live stack address on this thread and take excludes reentry.
        let scope = unsafe { &mut *raw.cast::<ModalPaint<'_>>() };
        if scope.window == hwnd && matches!(scope.result, Ok(true)) {
            scope.result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (scope.handler)(Event::Paint)
            }))
            .unwrap_or_else(|_| Err("Renderer panicked during native sizing".into()));
        }
    }
}

pub struct FWindowsApplication {
    pub window: FWindowsWindow,
}

impl FWindowsApplication {
    /// Open the standard editor client area.
    pub fn new() -> Result<Self, String> {
        Self::with_title("UE-Rust | Unreal Editor")
    }

    /// Choose per-monitor coordinates before registering any window.
    pub fn with_title(title: &str) -> Result<Self, String> {
        Self::open_client(title, true)
    }

    /// Use the standard editor extent even when the remote desktop is smaller.
    pub fn for_capture() -> Result<Self, String> {
        Self::open_client("UE-Rust | Unreal Editor", false)
    }

    /// Create the native surface with the process DPI policy already installed.
    fn open_client(title: &str, resizable: bool) -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: Process DPI awareness is set once before creating the first HWND.
        unsafe {
            HiDpi::SetProcessDpiAwarenessContext(HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        }
        .map_err(|e| format!("Failed to set process DPI: {e}"))?;
        let window = FWindowsWindow::create_client(1920, 1080, title, resizable)
            .map_err(|e| format!("Failed to create window: {e}"))?;
        Ok(Self { window })
    }

    /// Request a single notification when the pointer exits the client area.
    fn track_leave(&self) -> Result<(), String> {
        use windows::Win32::UI::Input::KeyboardAndMouse as mouse;
        let mut tracking = mouse::TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<mouse::TRACKMOUSEEVENT>() as u32,
            dwFlags: mouse::TME_LEAVE,
            hwndTrack: self.window.handle(),
            dwHoverTime: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The live window belongs to this thread and the initialized request spans the call.
        unsafe { mouse::TrackMouseEvent(&mut tracking) }
            .map_err(|e| format!("Register mouse leave for the application window: {e}"))
    }

    /// Translate OS messages into editor input without storing Rust pointers in Win32.
    pub fn run(
        &self,
        mut handler: impl FnMut(Event) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut msg = MSG::default();
        const WM_MOUSELEAVE: u32 = 0x02a3;
        let mut tracking = false;
        let mut high = None;
        let mut modifiers = 0u8;
        loop {
            #[allow(unsafe_code)]
            // SAFETY: MSG is writable for the duration of the blocking call.
            let status = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
            if status < 0 {
                return Err(format!(
                    "Message retrieval failed: {}",
                    windows::core::Error::from_win32()
                ));
            }
            if status == 0 {
                return Ok(());
            }
            let x = msg.lParam.0 as i16 as i32;
            let y = (msg.lParam.0 >> 16) as i16 as i32;
            let packet = if msg.message == WM_INPUT && msg.hwnd == self.window.handle() {
                FRawMouseInput::read(msg.lParam)
            } else {
                Ok(None)
            };
            let shift = modifiers & 3 != 0;
            let control = modifiers & 12 != 0;
            let mouse_keys = FModifierKeysState {
                alt: modifiers & 48 != 0,
                ..FModifierKeysState::from_mouse_flags(msg.wParam.0)
            };
            let input = match msg.message {
                WM_PAINT => Some(Event::Paint),
                WM_MOUSEMOVE if msg.hwnd == self.window.handle() => {
                    if !tracking && !self.window.has_capture() {
                        self.track_leave()
                            .map_err(|e| format!("Begin client pointer tracking: {e}"))?;
                        tracking = true;
                    }
                    Some(Event::Pointer(x, y))
                }
                WM_MOUSELEAVE if msg.hwnd == self.window.handle() => {
                    tracking = false;
                    Some(Event::PointerLeave)
                }
                WM_LBUTTONDBLCLK => Some(Event::DoubleClick(x, y, mouse_keys)),
                WM_LBUTTONDOWN | WM_LBUTTONUP => Some(Event::Button(
                    msg.message == WM_LBUTTONDOWN,
                    x,
                    y,
                    mouse_keys,
                )),
                WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP => {
                    Some(Event::RightButton(msg.message != WM_RBUTTONUP, x, y))
                }
                WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_MBUTTONUP => {
                    Some(Event::MiddleButton(msg.message != WM_MBUTTONUP, x, y))
                }
                WM_MOUSEWHEEL if msg.hwnd == self.window.handle() => {
                    let delta = (msg.wParam.0 >> 16) as i16;
                    let (x, y) = self
                        .window
                        .screen_to_client(x, y)
                        .map_err(|e| format!("Resolve wheel position: {e}"))?;
                    (delta != 0).then_some(Event::Wheel(f32::from(delta) / 120., x, y, mouse_keys))
                }
                WM_CHAR if msg.hwnd == self.window.handle() => {
                    let unit = msg.wParam.0 as u16;
                    if (0xd800..=0xdbff).contains(&unit) {
                        high = Some(unit);
                        None
                    } else {
                        let scalar = match (high.take(), unit) {
                            (Some(lead), 0xdc00..=0xdfff) => {
                                0x10000 + ((lead as u32 - 0xd800) << 10) + (unit as u32 - 0xdc00)
                            }
                            _ => unit as u32,
                        };
                        char::from_u32(scalar)
                            .filter(|ch| !ch.is_control())
                            .map(Event::Character)
                    }
                }
                WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
                    if matches!(msg.wParam.0, 16..=18) =>
                {
                    let code = message_input::modifier_key(msg.wParam.0, msg.lParam.0 as usize);
                    let bit = 1u8 << (code - 160);
                    let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
                    if down == (modifiers & bit != 0) {
                        None
                    } else if down {
                        modifiers |= bit;
                        Some(Event::Key(code))
                    } else {
                        modifiers &= !bit;
                        Some(Event::KeyUp(code))
                    }
                }
                WM_SYSKEYDOWN if msg.lParam.0 & (1 << 29) != 0 && msg.lParam.0 & (1 << 30) == 0 => {
                    Some(Event::AltKey(msg.wParam.0))
                }
                WM_KEYDOWN
                    if shift
                        && !control
                        && matches!(msg.wParam.0, 0x70 | 72)
                        && msg.lParam.0 & (1 << 30) == 0 =>
                {
                    Some(Event::ShiftKey(msg.wParam.0))
                }
                WM_KEYDOWN if shift && !control && matches!(msg.wParam.0, 35..=37 | 39) => {
                    Some(Event::ShiftNavigation(msg.wParam.0))
                }
                WM_KEYDOWN if control && msg.wParam.0 == 32 && msg.lParam.0 & (1 << 30) == 0 => {
                    Some(Event::ToggleDrawer)
                }
                WM_KEYDOWN if control && msg.lParam.0 & (1 << 30) == 0 => {
                    Some(Event::ControlKey(msg.wParam.0))
                }
                WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => Some(Event::Key(msg.wParam.0)),
                WM_KEYUP | WM_SYSKEYUP => Some(Event::KeyUp(msg.wParam.0)),
                FOCUS_LOST => {
                    modifiers = 0;
                    Some(Event::Blur)
                }
                _ => None,
            };
            if !ModalPaint::dispatch(self.window.handle(), &msg, &mut handler)
                .map_err(|e| format!("Native resize paint: {e}"))?
            {
                return Ok(());
            }
            let input = packet
                .map_err(|e| format!("Process WM_INPUT: {e}"))?
                .map(Event::RawMouse)
                .or(input);
            if msg.hwnd == self.window.handle()
                && let Some(event) = input
            {
                let paint = matches!(event, Event::Paint);
                if !handler(event).map_err(|e| format!("Window event failed: {e}"))? {
                    return Ok(());
                }
                if !paint {
                    self.window
                        .invalidate()
                        .map_err(|e| format!("Input redraw failed: {e}"))?;
                }
            }
        }
    }
}
