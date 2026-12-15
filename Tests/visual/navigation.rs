use application_core::{Event, FWindowsApplication};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::WindowsAndMessaging as win,
};

/// Verify physical hit zones and the maximized work area on the actual desktop.
fn zones(app: &FWindowsApplication) -> Result<(), String> {
    use windows::Win32::{Foundation::RECT, Graphics::Gdi};
    let window = &app.window;
    let hwnd = window.handle();
    let (width, height) = window.size().map_err(|e| format!("Initial bounds: {e}"))?;
    let (x, y) = (width as i32 - 1, height as i32 - 1);
    let mut rect = RECT::default();
    #[allow(unsafe_code)]
    // SAFETY: The test owns this HWND and all output descriptors during synchronous calls.
    unsafe {
        win::GetWindowRect(hwnd, &mut rect).map_err(|e| format!("Outer bounds: {e}"))?;
        assert_eq!(
            (rect.right - rect.left, rect.bottom - rect.top),
            (x + 1, y + 1)
        );
        let hit = |a: i32, b: i32| {
            let point = ((b as u16 as usize) << 16) | (a as u16 as usize);
            win::SendMessageW(hwnd, win::WM_NCHITTEST, WPARAM(0), LPARAM(point as isize)).0 as u32
        };
        for (a, b, zone) in [
            (0, 0, win::HTTOPLEFT),
            (x / 2, 0, win::HTTOP),
            (x, 0, win::HTTOPRIGHT),
            (0, y / 2, win::HTLEFT),
            (x, y / 2, win::HTRIGHT),
            (0, y, win::HTBOTTOMLEFT),
            (x / 2, y, win::HTBOTTOM),
            (x, y, win::HTBOTTOMRIGHT),
            (x / 2, y / 2, win::HTCLIENT),
        ] {
            assert_eq!(
                hit(rect.left + a, rect.top + b),
                zone,
                "Native window zone at {a},{b}"
            );
        }
        let mut limits = win::MINMAXINFO::default();
        win::SendMessageW(
            hwnd,
            win::WM_GETMINMAXINFO,
            WPARAM(0),
            LPARAM(std::ptr::from_mut(&mut limits) as isize),
        );
        assert!(limits.ptMinTrackSize.x >= 900 && limits.ptMinTrackSize.y >= 640);
        window.maximize();
        let monitor = Gdi::MonitorFromWindow(hwnd, Gdi::MONITOR_DEFAULTTONEAREST);
        let mut info = Gdi::MONITORINFO {
            cbSize: std::mem::size_of::<Gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        Gdi::GetMonitorInfoW(monitor, &mut info)
            .ok()
            .map_err(|e| format!("Monitor work area: {e}"))?;
        let work = info.rcWork;
        assert!(window.is_maximized());
        let maximized = window.size().map_err(|e| format!("Maximized size: {e}"))?;
        assert_eq!(
            maximized,
            (
                (work.right - work.left) as u32,
                (work.bottom - work.top) as u32
            )
        );
        assert_eq!(hit(work.left, work.top), win::HTCLIENT);
        window.maximize();
        assert!(!window.is_maximized());
    }
    Ok(())
}

/// Exercise synchronous WM_PAINT delivery before the native size loop exits.
fn modal_paint(app: &FWindowsApplication) -> Result<(), String> {
    let hwnd = app.window.handle();
    let (w, h) = app
        .window
        .size()
        .map_err(|e| format!("Size message extent: {e}"))?;
    for (msg, key, data) in [
        (win::WM_ENTERSIZEMOVE, 0, 0),
        (
            win::WM_SIZE,
            win::SIZE_RESTORED as usize,
            ((h << 16) | w) as isize,
        ),
        (win::WM_EXITSIZEMOVE, 0, 0),
        (win::WM_KEYDOWN, 0x87, 1),
    ] {
        #[allow(unsafe_code)]
        // SAFETY: All messages target the owned test window and carry only integer data.
        unsafe { win::PostMessageW(hwnd, msg, WPARAM(key), LPARAM(data)) }
            .map_err(|e| format!("Post modal event {msg}: {e}"))?;
    }
    let mut paints = 0;
    app.run(|event| {
        match event {
            Event::Paint => paints += 1,
            Event::Key(0x87) => return Ok(false),
            _ => {}
        }
        Ok(true)
    })
    .map_err(|e| format!("Process native resize messages: {e}"))?;
    if paints == 0 {
        return Err("Missing synchronous paint during sizing".into());
    }
    eprintln!("Painted during modal resize before returning to the main pump");
    Ok(())
}

/// Resize and restore the live chain, verifying both extents by D3D12 readback.
pub fn resize(
    app: &FWindowsApplication,
    renderer: &mut renderer::FSceneRenderer,
) -> Result<(), String> {
    let original = app
        .window
        .size()
        .map_err(|e| format!("Original client area: {e}"))?;
    let world = ue_engine::UWorld::default();
    // A high-DPI minimum may exceed the desktop's maximum tracking width.
    let mut limits = win::MINMAXINFO::default();
    #[allow(unsafe_code)]
    // SAFETY: The owning thread synchronously queries its window and live tracking limits.
    unsafe {
        limits.ptMaxTrackSize.x = win::GetSystemMetrics(win::SM_CXMAXTRACK);
        limits.ptMaxTrackSize.y = win::GetSystemMetrics(win::SM_CYMAXTRACK);
        win::SendMessageW(
            app.window.handle(),
            win::WM_GETMINMAXINFO,
            WPARAM(0),
            LPARAM(std::ptr::from_mut(&mut limits) as isize),
        );
    }
    let adjust = |value: u32, delta: u32, min: i32, max: i32| {
        let low = min.max(1) as u32;
        let high = max.max(min).max(1) as u32;
        if value >= low + delta {
            value - delta
        } else {
            value.saturating_add(delta).clamp(low, high)
        }
    };
    let resized = (
        adjust(
            original.0,
            64,
            limits.ptMinTrackSize.x,
            limits.ptMaxTrackSize.x,
        ),
        adjust(
            original.1,
            32,
            limits.ptMinTrackSize.y,
            limits.ptMaxTrackSize.y,
        ),
    );
    eprintln!(
        "Resize limits {:?} to {:?}, client {original:?} -> {resized:?}",
        limits.ptMinTrackSize, limits.ptMaxTrackSize
    );
    assert_ne!(resized, original);
    for (w, h) in [resized, original] {
        #[allow(unsafe_code)]
        // SAFETY: The live test window is resized synchronously on its UI thread.
        unsafe {
            win::SetWindowPos(
                app.window.handle(),
                None,
                0,
                0,
                w as i32,
                h as i32,
                win::SWP_NOMOVE | win::SWP_NOZORDER | win::SWP_NOACTIVATE,
            )
        }
        .map_err(|e| format!("Resize {w}x{h}: {e}"))?;
        let actual = app
            .window
            .size()
            .map_err(|e| format!("Resized client: {e}"))?;
        assert_eq!(actual, (w, h));
        let slate = vec![255; (w * h * 4) as usize];
        let pixels = renderer
            .render_timed(&[], &world, actual, &slate, true, &mut Default::default())
            .map_err(|e| format!("Draw {w}x{h}: {e}"))?
            .ok_or("Missing resized buffer")?;
        assert_eq!(pixels.len(), slate.len());
        assert!(pixels == slate);
    }
    eprintln!("Verified eight resize zones, maximized work area and D3D12 resize round trip");
    Ok(())
}

/// Exercise native mouse buttons, signed coordinates and key transitions on the test window.
pub fn run(app: &FWindowsApplication) -> Result<(), String> {
    zones(app).map_err(|e| format!("Window frame: {e}"))?;
    modal_paint(app).map_err(|e| format!("Modal paint: {e}"))?;
    for enabled in [true, false] {
        app.window
            .set_high_precision_mouse_mode(enabled)
            .map_err(|e| format!("Toggle raw input: {e}"))?;
    }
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
        (win::WM_KEYDOWN, 0x70, 1),
        (win::WM_KEYUP, 0x70, 0xc0000001),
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
            Event::ShiftKey(0x70) => events.push(11),
            Event::ShiftNavigation(37) => events.push(9),
            Event::Key(37) => events.push(10),
            Event::Key(0x87) => return Ok(false),
            _ => {}
        }
        Ok(true)
    })
    .map_err(|e| format!("Navigation dispatch failed: {e}"))?;
    if events != [1, 2, 3, 4, 5, 6, 7, 8, 11, 9, 10] {
        return Err(format!("Unexpected native navigation events {events:?}"));
    }
    Ok(())
}
