use std::{env, fs, path::Path};
use ubt::visual::{HEIGHT, WIDTH};
use windows::Win32::{Foundation as win, Graphics::Gdi as gdi, Storage::Xps as xps};
use windows::Win32::{
    System::Threading as process,
    UI::{HiDpi as dpi, WindowsAndMessaging as wm},
};

/// Read the exact window identity supplied by the interactive desktop.
fn number(name: &str) -> Result<usize, String> {
    env::var(name)
        .map_err(|e| format!("Missing {name}: {e}"))?
        .parse()
        .map_err(|e| format!("Invalid {name}: {e}"))
}

/// Check ownership, window class and executable path before touching an external window.
fn editor() -> Result<win::HWND, String> {
    let pid = u32::try_from(
        number("UE_REFERENCE_PID").map_err(|e| format!("Process selection failed: {e}"))?,
    )
    .map_err(|e| format!("Invalid PID: {e}"))?;
    let hwnd = win::HWND(
        number("UE_REFERENCE_HWND").map_err(|e| format!("Window selection failed: {e}"))? as *mut _,
    );
    let root = env::var_os("UE_ENGINE_DIR")
        .ok_or("UE_ENGINE_DIR must point to the reference Engine directory")?;
    let expected = Path::new(&root)
        .join("Binaries/Win64/UnrealEditor.exe")
        .canonicalize()
        .map_err(|e| format!("Invalid reference engine: {e}"))?;
    let mut owner = 0;
    let mut class = [0u16; 128];
    let mut filename = [0u16; 32768];
    let mut len = filename.len() as u32;
    #[allow(unsafe_code)]
    // SAFETY: All output buffers and lengths are valid and the process handle is closed after the query.
    unsafe {
        wm::GetWindowThreadProcessId(hwnd, Some(&mut owner));
        let n = wm::GetClassNameW(hwnd, &mut class);
        if owner != pid
            || pid == 0
            || !wm::IsWindowVisible(hwnd).as_bool()
            || String::from_utf16_lossy(&class[..n as usize]) != "UnrealWindow"
        {
            return Err("Expected a visible UnrealWindow owned by the selected PID".into());
        }
        let handle = process::OpenProcess(process::PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| format!("Reference process access failed: {e}"))?;
        let read = process::QueryFullProcessImageNameW(
            handle,
            process::PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(filename.as_mut_ptr()),
            &mut len,
        );
        win::CloseHandle(handle).map_err(|e| format!("Process handle release failed: {e}"))?;
        read.map_err(|e| format!("Process filename failed: {e}"))?;
    }
    let actual = String::from_utf16(&filename[..len as usize])
        .map_err(|e| format!("Invalid executable path: {e}"))?;
    if Path::new(&actual)
        .canonicalize()
        .map_err(|e| format!("Reference path check failed: {e}"))?
        != expected
    {
        return Err(format!("Unexpected executable {actual}"));
    }
    Ok(hwnd)
}

/// Measure the actual client area after resizing the editor in physical pixels.
fn resize(hwnd: win::HWND) -> Result<(), String> {
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    let mut client = win::RECT::default();
    let mut outer = win::RECT::default();
    #[allow(unsafe_code)]
    // SAFETY: The validated HWND belongs to the selected reference process and both rectangles are writable.
    unsafe {
        let scale = dpi::GetDpiForWindow(hwnd);
        if scale == 0 {
            return Err("Window DPI unavailable".into());
        }
        eprintln!("Reference DPI {scale}");
        if scale != 96
            && env::var_os("UE_REFERENCE_DIAGNOSTIC").as_deref() != Some(std::ffi::OsStr::new("1"))
        {
            return Err(format!("Reference requires 96 DPI, measured {scale}"));
        }
        if wm::IsZoomed(hwnd).as_bool() || wm::IsIconic(hwnd).as_bool() {
            let _was_visible = wm::ShowWindow(hwnd, wm::SW_RESTORE);
        }
        wm::GetClientRect(hwnd, &mut client).map_err(|e| format!("Client bounds failed: {e}"))?;
        if (client.right, client.bottom) != (w, h) {
            wm::GetWindowRect(hwnd, &mut outer).map_err(|e| format!("Outer bounds failed: {e}"))?;
            wm::SetWindowPos(
                hwnd,
                None,
                0,
                0,
                w + outer.right - outer.left - client.right,
                h + outer.bottom - outer.top - client.bottom,
                wm::SWP_NOMOVE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE,
            )
            .map_err(|e| format!("Reference resize failed: {e}"))?;
            wm::GetClientRect(hwnd, &mut client)
                .map_err(|e| format!("Resized bounds failed: {e}"))?;
        }
    }
    if (client.right, client.bottom) != (w, h) {
        return Err(format!("Reference is {}x{}", client.right, client.bottom));
    }
    Ok(())
}

/// Capture the client surface directly without collecting the surrounding desktop.
fn pixels(hwnd: win::HWND) -> Result<Vec<u8>, String> {
    let info = gdi::BITMAPINFO {
        bmiHeader: gdi::BITMAPINFOHEADER {
            biSize: std::mem::size_of::<gdi::BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH as i32,
            biHeight: -(HEIGHT as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut ptr = std::ptr::null_mut();
    #[allow(unsafe_code)]
    // SAFETY: A top-down 32-bit DIB owns exactly four bytes per pixel until deselection and deletion.
    unsafe {
        let dc = gdi::CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err("Failed to create reference DC".into());
        }
        let result = (|| {
            let bitmap = gdi::CreateDIBSection(dc, &info, gdi::DIB_RGB_COLORS, &mut ptr, None, 0)
                .map_err(|e| format!("Reference DIB failed: {e}"))?;
            let old = gdi::SelectObject(dc, bitmap);
            let data = if old.is_invalid() || ptr.is_null() {
                Err("Reference bitmap selection failed".to_string())
            } else {
                let len = (WIDTH * HEIGHT * 4) as usize;
                ptr.cast::<u8>().write_bytes(0, len);
                let flags = xps::PRINT_WINDOW_FLAGS(xps::PW_CLIENTONLY.0 | 2);
                if xps::PrintWindow(hwnd, dc, flags).as_bool() && gdi::GdiFlush().as_bool() {
                    let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len);
                    Ok(bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[2], p[1], p[0]])
                        .collect::<Vec<_>>())
                } else {
                    Err("Reference client rendering failed".into())
                }
            };
            if !old.is_invalid() && gdi::SelectObject(dc, old).is_invalid() {
                return Err("Bitmap deselection failed".into());
            }
            gdi::DeleteObject(bitmap)
                .ok()
                .map_err(|e| format!("Bitmap deletion failed: {e}"))?;
            data
        })();
        gdi::DeleteDC(dc)
            .ok()
            .map_err(|e| format!("Reference DC release failed: {e}"))?;
        result
    }
}

/// Save a native-size reference PNG outside the repository and reject blank captures.
pub fn capture(path: &Path) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or("Missing reference parent")?
        .canonicalize()
        .map_err(|e| format!("Reference directory failed: {e}"))?;
    let repo = ubt::root()
        .canonicalize()
        .map_err(|e| format!("Workspace path failed: {e}"))?;
    if dir.starts_with(repo) {
        return Err("Keep external reference captures outside the checkout".into());
    }
    let hwnd = editor().map_err(|e| format!("Invalid reference selection: {e}"))?;
    #[allow(unsafe_code)]
    // SAFETY: Only this test thread adopts physical coordinates during the window queries.
    let old = unsafe {
        dpi::SetThreadDpiAwarenessContext(dpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
    };
    if old.0.is_null() {
        return Err("Reference DPI awareness failed".into());
    }
    let result = resize(hwnd).and_then(|()| pixels(hwnd));
    #[allow(unsafe_code)]
    // SAFETY: Restore the same thread's previously returned awareness context.
    let restored = unsafe { dpi::SetThreadDpiAwarenessContext(old) };
    if restored.0.is_null() {
        return Err("DPI context restoration failed".into());
    }
    let data = result.map_err(|e| format!("Client capture failed: {e}"))?;
    if data.as_chunks::<3>().0.iter().all(|p| p == &data[..3]) {
        return Err("Blank reference client".into());
    }
    let file =
        fs::File::create_new(path).map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Reference header failed: {e}"))?;
    writer
        .write_image_data(&data)
        .map_err(|e| format!("Reference pixels failed: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("Reference PNG failed: {e}"))?;
    eprintln!("Captured {WIDTH}x{HEIGHT} to {}", path.display());
    Ok(())
}
