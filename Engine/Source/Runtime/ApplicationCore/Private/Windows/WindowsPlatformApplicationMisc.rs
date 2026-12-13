use super::FWindowsWindow;
use windows::Win32::{
    Foundation as win,
    System::{DataExchange as data, Memory as mem},
};

const CF_UNICODETEXT: u32 = 13;

struct Clipboard;

impl Clipboard {
    /// Hold the clipboard open on the UI thread for one operation.
    fn open(window: &FWindowsWindow) -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: The editor owns this live HWND for the entire operation.
        unsafe { data::OpenClipboard(window.handle()) }
            .map_err(|e| format!("Open Windows clipboard: {e}"))?;
        Ok(Self)
    }

    /// Handle the final unlock, where a zero return value also indicates success.
    fn unlock(block: win::HGLOBAL) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: Each caller has just completed one successful GlobalLock on this handle.
        unsafe {
            win::SetLastError(win::ERROR_SUCCESS);
            if mem::GlobalUnlock(block).is_err() {
                let error = win::GetLastError();
                if error != win::ERROR_SUCCESS {
                    return Err(format!("Unlock clipboard storage: {error:?}"));
                }
            }
        }
        Ok(())
    }
}

impl Drop for Clipboard {
    /// Close the thread's clipboard even on a failed conversion.
    fn drop(&mut self) {
        #[allow(unsafe_code)]
        // SAFETY: A guard exists only after OpenClipboard succeeds on this thread.
        let result = unsafe { data::CloseClipboard() };
        if let Err(error) = result {
            tracing::warn!(%error, "Close Windows clipboard failed");
        }
    }
}

impl FWindowsWindow {
    /// Transfer a movable, null-terminated Unicode block to Windows.
    pub fn clipboard_copy(&self, text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let size = std::mem::size_of_val(units.as_slice());
        #[allow(unsafe_code)]
        // SAFETY: The newly allocated block remains owned until Windows accepts it.
        let block = unsafe {
            let handle = mem::GlobalAlloc(mem::GMEM_MOVEABLE, size)
                .map_err(|e| format!("Allocate clipboard text: {e}"))?;
            let block = windows::core::Owned::new(handle);
            let dst = mem::GlobalLock(handle).cast::<u16>();
            if dst.is_null() {
                return Err(format!(
                    "Lock clipboard destination: {}",
                    std::io::Error::last_os_error()
                ));
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len());
            block
        };
        Clipboard::unlock(*block).map_err(|e| format!("Publish text: {e}"))?;
        let _clipboard = Clipboard::open(self).map_err(|e| format!("Copy text: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The clipboard is open and the movable block is unlocked and initialized.
        unsafe {
            data::EmptyClipboard().map_err(|e| format!("Clear clipboard: {e}"))?;
            data::SetClipboardData(CF_UNICODETEXT, win::HANDLE(block.0))
                .map_err(|e| format!("Publish clipboard text: {e}"))?;
        }
        std::mem::forget(block);
        Ok(())
    }

    /// Decode Unicode without reading past the Windows-owned allocation.
    pub fn clipboard_paste(&self) -> Result<Option<String>, String> {
        let _clipboard = Clipboard::open(self).map_err(|e| format!("Paste text: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The clipboard stays open and the handle stays locked while reading its bounded text.
        let (block, text) = unsafe {
            if data::IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
                return Ok(None);
            }
            let handle = data::GetClipboardData(CF_UNICODETEXT)
                .map_err(|e| format!("Read clipboard handle: {e}"))?;
            let block = win::HGLOBAL(handle.0);
            let size = mem::GlobalSize(block);
            if size < 2 || size > isize::MAX as usize {
                return Err(format!("Invalid clipboard allocation size {size}"));
            }
            let src = mem::GlobalLock(block).cast::<u16>();
            if src.is_null() {
                return Err(format!(
                    "Lock clipboard source: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let mut len = 0;
            while len < size / 2 && *src.add(len) != 0 {
                len += 1;
            }
            let units = std::slice::from_raw_parts(src, len);
            (block, String::from_utf16(units))
        };
        Clipboard::unlock(block).map_err(|e| format!("Read text: {e}"))?;
        text.map(Some)
            .map_err(|e| format!("Decode clipboard UTF-16: {e}"))
    }
}
