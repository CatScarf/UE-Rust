#[path = "WindowsPlatformApplicationMisc.rs"]
mod misc;
#[path = "WindowsWindow.rs"]
mod native;
pub use native::FWindowsWindow;
use windows::Win32::UI::{HiDpi, WindowsAndMessaging::*};

#[derive(Clone, Copy)]
pub struct FModifierKeysState {
    pub shift: bool,
    pub control: bool,
}

impl FModifierKeysState {
    /// Decode the modifier flags recorded with the Win32 mouse message.
    pub fn from_mouse_flags(flags: usize) -> Self {
        const MK_SHIFT: usize = 0x0004;
        const MK_CONTROL: usize = 0x0008;
        Self {
            shift: flags & MK_SHIFT != 0,
            control: flags & MK_CONTROL != 0,
        }
    }
}

pub enum Event {
    Paint,
    Pointer(i32, i32),
    Button(bool, i32, i32, FModifierKeysState),
    RightButton(bool, i32, i32),
    MiddleButton(bool, i32, i32),
    KeyUp(usize),
    Wheel(f32),
    Key(usize),
    Character(char),
    ControlKey(usize),
    ShiftNavigation(usize),
    ToggleDrawer,
    Blur,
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
        #[allow(unsafe_code)]
        // SAFETY: Process DPI awareness is set once before creating the first HWND.
        unsafe {
            HiDpi::SetProcessDpiAwarenessContext(HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        }
        .map_err(|e| format!("Failed to set process DPI: {e}"))?;
        let window = FWindowsWindow::create(1920, 1080, title)
            .map_err(|e| format!("Failed to create window: {e}"))?;
        Ok(Self { window })
    }

    /// Translate OS messages into editor input without storing Rust pointers in Win32.
    pub fn run(
        &self,
        mut handler: impl FnMut(Event) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut msg = MSG::default();
        let mut high = None;
        let mut control = false;
        let mut shift = false;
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
            let input = match msg.message {
                WM_PAINT => Some(Event::Paint),
                WM_MOUSEMOVE => Some(Event::Pointer(x, y)),
                WM_LBUTTONDOWN | WM_LBUTTONUP => Some(Event::Button(
                    msg.message == WM_LBUTTONDOWN,
                    x,
                    y,
                    FModifierKeysState::from_mouse_flags(msg.wParam.0),
                )),
                WM_RBUTTONDOWN | WM_RBUTTONUP => {
                    Some(Event::RightButton(msg.message == WM_RBUTTONDOWN, x, y))
                }
                WM_MBUTTONDOWN | WM_MBUTTONUP => {
                    Some(Event::MiddleButton(msg.message == WM_MBUTTONDOWN, x, y))
                }
                WM_MOUSEWHEEL => Some(Event::Wheel((msg.wParam.0 >> 16) as i16 as f32 / 120.)),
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
                WM_KEYDOWN | WM_KEYUP if msg.wParam.0 == 0x10 => {
                    shift = msg.message == WM_KEYDOWN;
                    None
                }
                WM_KEYDOWN if shift && !control && matches!(msg.wParam.0, 35..=37 | 39) => {
                    Some(Event::ShiftNavigation(msg.wParam.0))
                }
                WM_KEYDOWN | WM_KEYUP if msg.wParam.0 == 0x11 => {
                    control = msg.message == WM_KEYDOWN;
                    None
                }
                WM_KEYDOWN if control && msg.wParam.0 == 32 && msg.lParam.0 & (1 << 30) == 0 => {
                    Some(Event::ToggleDrawer)
                }
                WM_KEYDOWN if control && msg.lParam.0 & (1 << 30) == 0 => {
                    Some(Event::ControlKey(msg.wParam.0))
                }
                WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => Some(Event::Key(msg.wParam.0)),
                WM_KEYUP => Some(Event::KeyUp(msg.wParam.0)),
                WM_KILLFOCUS => {
                    control = false;
                    shift = false;
                    Some(Event::Blur)
                }
                _ => None,
            };
            #[allow(unsafe_code)]
            // SAFETY: Dispatch uses the unchanged MSG returned on the owning UI thread.
            unsafe {
                let _translated = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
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
