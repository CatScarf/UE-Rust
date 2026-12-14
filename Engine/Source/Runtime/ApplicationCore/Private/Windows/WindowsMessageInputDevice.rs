use super::FWindowsWindow;
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    UI::{Input as raw, WindowsAndMessaging as win},
};

/// Distinguish Shift by scan code and Control or Alt by the extended-key flag.
pub(super) fn modifier_key(code: usize, flags: usize) -> usize {
    let right = if code == 16 {
        (flags >> 16) & 255 == 0x36
    } else {
        flags & (1 << 24) != 0
    };
    160 + (code - 16) * 2 + usize::from(right)
}

#[derive(Clone, Copy)]
pub struct FRawMouseInput {
    pub movement: [i32; 2],
    pub absolute: bool,
    buttons: u32,
    pub wheel: f32,
}

impl FRawMouseInput {
    /// Preserve simultaneous button changes from a single HID report.
    pub fn buttons(self, mut emit: impl FnMut(usize, bool)) {
        for (key, down, up) in [
            (
                1,
                win::RI_MOUSE_LEFT_BUTTON_DOWN,
                win::RI_MOUSE_LEFT_BUTTON_UP,
            ),
            (
                2,
                win::RI_MOUSE_RIGHT_BUTTON_DOWN,
                win::RI_MOUSE_RIGHT_BUTTON_UP,
            ),
            (
                4,
                win::RI_MOUSE_MIDDLE_BUTTON_DOWN,
                win::RI_MOUSE_MIDDLE_BUTTON_UP,
            ),
            (5, win::RI_MOUSE_BUTTON_4_DOWN, win::RI_MOUSE_BUTTON_4_UP),
            (6, win::RI_MOUSE_BUTTON_5_DOWN, win::RI_MOUSE_BUTTON_5_UP),
        ] {
            if self.buttons & down != 0 {
                emit(key, true);
            }
            if self.buttons & up != 0 {
                emit(key, false);
            }
        }
    }

    /// Decode foreground mouse data before DefWindowProc releases the WM_INPUT handle.
    pub(super) fn read(data: LPARAM) -> Result<Option<Self>, String> {
        let mut packet = raw::RAWINPUT::default();
        let mut bytes = size_of::<raw::RAWINPUT>() as u32;
        #[allow(unsafe_code)]
        // SAFETY: The aligned destination has the advertised size and the message is still live.
        let copied = unsafe {
            raw::GetRawInputData(
                raw::HRAWINPUT(data.0 as *mut _),
                raw::RID_INPUT,
                Some(std::ptr::from_mut(&mut packet).cast()),
                &mut bytes,
                size_of::<raw::RAWINPUTHEADER>() as u32,
            )
        };
        if copied == u32::MAX {
            return Err(format!(
                "GetRawInputData: {}",
                windows::core::Error::from_win32()
            ));
        }
        if packet.header.dwType != raw::RIM_TYPEMOUSE.0 {
            return Ok(None);
        }
        if (copied as usize) < size_of::<raw::RAWINPUTHEADER>() + size_of::<raw::RAWMOUSE>() {
            return Err(format!("Short raw mouse packet ({copied} bytes)"));
        }
        #[allow(unsafe_code)]
        // SAFETY: The header and byte count identify a complete RAWMOUSE payload.
        let (mouse, changes) = unsafe {
            let mouse = packet.data.mouse;
            (mouse, mouse.Anonymous.Anonymous)
        };
        let buttons = u32::from(changes.usButtonFlags);
        let wheel = if buttons & win::RI_MOUSE_WHEEL != 0 {
            f32::from(changes.usButtonData as i16) / win::WHEEL_DELTA as f32
        } else {
            0.
        };
        let absolute = mouse.usFlags.0 & raw::MOUSE_MOVE_ABSOLUTE.0 != 0;
        let mut movement = [mouse.lLastX, mouse.lLastY];
        if absolute {
            let metrics = if mouse.usFlags.0 & raw::MOUSE_VIRTUAL_DESKTOP.0 != 0 {
                [win::SM_CXVIRTUALSCREEN, win::SM_CYVIRTUALSCREEN]
            } else {
                [win::SM_CXSCREEN, win::SM_CYSCREEN]
            };
            for (v, metric) in movement.iter_mut().zip(metrics) {
                #[allow(unsafe_code)]
                // SAFETY: Screen extent metrics require no pointer arguments.
                let span = unsafe { win::GetSystemMetrics(metric) };
                *v = (i64::from((*v).clamp(0, 65535)) * i64::from(span) / 65536) as i32;
            }
        }
        Ok(Some(Self {
            movement,
            absolute,
            buttons,
            wheel,
        }))
    }
}

impl FWindowsWindow {
    /// Route foreground HID mouse packets exclusively to the captured viewport.
    pub fn set_high_precision_mouse_mode(&self, enabled: bool) -> Result<(), String> {
        let device = raw::RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if enabled {
                raw::RIDEV_NOLEGACY
            } else {
                raw::RIDEV_REMOVE
            },
            hwndTarget: if enabled {
                self.handle()
            } else {
                HWND::default()
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The descriptor is live through registration and removal has a null target.
        unsafe { raw::RegisterRawInputDevices(&[device], size_of::<raw::RAWINPUTDEVICE>() as u32) }
            .map_err(|e| format!("Set raw mouse mode to {enabled}: {e}"))
    }
}
