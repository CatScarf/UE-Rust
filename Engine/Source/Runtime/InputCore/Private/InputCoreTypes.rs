#[path = "Windows/WindowsPlatformInput.rs"]
mod windows;

pub struct FInputKeyManager;

impl FInputKeyManager {
    /// Resolve virtual keys to serialized FKey names without allocating per event.
    pub fn key_from_codes(code: usize) -> Option<&'static str> {
        const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        const NUMBERS: [&str; 10] = [
            "Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
        ];
        match code {
            48..=57 => Some(NUMBERS[code - 48]),
            65..=90 => Some(&LETTERS[code - 65..code - 64]),
            _ => windows::key_name(code),
        }
    }
}
