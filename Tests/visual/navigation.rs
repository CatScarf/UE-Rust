use application_core::{Event, FWindowsApplication};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::WindowsAndMessaging as win,
};

/// Exercise native mouse buttons, signed coordinates and key transitions on the test window.
pub fn run(app: &FWindowsApplication) -> Result<(), String> {
    let point = (42 << 16) | 0xfffd;
    for (message, key, data) in [
        (win::WM_RBUTTONDOWN, 2, point),
        (win::WM_KEYDOWN, 87, 1),
        (win::WM_KEYDOWN, 87, (1 << 30) | 1),
        (win::WM_KEYUP, 87, 0xc0000001),
        (win::WM_RBUTTONUP, 0, point),
        (win::WM_MBUTTONDOWN, 16, point),
        (win::WM_MBUTTONUP, 0, point),
        (win::WM_KEYDOWN, 17, 1),
        (win::WM_KEYDOWN, 50, 1),
        (win::WM_KEYUP, 50, 0xc0000001),
        (win::WM_KEYUP, 17, 0xc0000001),
        (win::WM_KEYDOWN, 50, 1),
        (win::WM_KEYUP, 50, 0xc0000001),
        (win::WM_KEYDOWN, 16, 1),
        (win::WM_KEYDOWN, 37, 1),
        (win::WM_KEYUP, 37, 0xc0000001),
        (win::WM_KEYUP, 16, 0xc0000001),
        (win::WM_KEYDOWN, 37, 1),
        (win::WM_KEYUP, 37, 0xc0000001),
        (win::WM_KEYDOWN, 0x87, 1),
    ] {
        #[allow(unsafe_code)]
        // SAFETY: The test owns the live window and sends only scalar message parameters.
        unsafe { win::PostMessageW(app.window.handle(), message, WPARAM(key), LPARAM(data)) }
            .map_err(|e| format!("Navigation message {message} failed: {e}"))?;
    }
    let mut events = Vec::new();
    app.run(|event| {
        match event {
            Event::RightButton(down, -3, 42) => events.push(if down { 1 } else { 4 }),
            Event::Key(87) => events.push(2),
            Event::KeyUp(87) => events.push(3),
            Event::MiddleButton(down, -3, 42) => events.push(if down { 5 } else { 6 }),
            Event::ControlKey(50) => events.push(7),
            Event::Key(50) => events.push(8),
            Event::ShiftNavigation(37) => events.push(9),
            Event::Key(37) => events.push(10),
            Event::Key(0x87) => return Ok(false),
            _ => {}
        }
        Ok(true)
    })
    .map_err(|e| format!("Navigation dispatch failed: {e}"))?;
    if events != [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] {
        return Err(format!("Unexpected native navigation events {events:?}"));
    }
    Ok(())
}
