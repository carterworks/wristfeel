//! The functions the web page calls, on plain integers, so the page needs no generated
//! glue code: write the ROM at [`rom_buffer`], call [`translate_rom`], then read
//! [`output_length`] bytes at [`output_pointer`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::ristar_module;

static ROM: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static OUTPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// [`translate_rom`]'s result when the output is the game module.
pub const TRANSLATED: i32 = 0;
/// [`translate_rom`]'s result when the output is an error message in UTF-8.
pub const FAILED: i32 = 1;

/// Both buffers are replaced whole, so one left by a panic is still sound.
fn lock(buffer: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    buffer.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes room for a ROM of `length` bytes and returns where the page writes it. The
/// address is valid until the next call of `rom_buffer` or [`translate_rom`].
#[unsafe(no_mangle)]
pub extern "C" fn rom_buffer(length: usize) -> *mut u8 {
    let mut rom = lock(&ROM);
    *rom = vec![0; length];
    rom.as_mut_ptr()
}

/// Translates the ROM in [`rom_buffer`] and releases that buffer. Returns [`TRANSLATED`]
/// or [`FAILED`], which says what the output holds.
#[unsafe(no_mangle)]
pub extern "C" fn translate_rom() -> i32 {
    let rom = std::mem::take(&mut *lock(&ROM));
    let (status, output) = match ristar_module(&rom) {
        Ok(module) => (TRANSLATED, module),
        Err(error) => (FAILED, error.to_string().into_bytes()),
    };
    *lock(&OUTPUT) = output;
    status
}

/// The address of the last [`translate_rom`]'s output, valid until its next call.
#[unsafe(no_mangle)]
pub extern "C" fn output_pointer() -> *const u8 {
    lock(&OUTPUT).as_ptr()
}

/// The length in bytes of the last [`translate_rom`]'s output.
#[unsafe(no_mangle)]
pub extern "C" fn output_length() -> usize {
    lock(&OUTPUT).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_rom_leaves_its_message_in_the_output() {
        assert!(!rom_buffer(16).is_null());

        let status = translate_rom();

        assert_eq!(status, FAILED);
        assert!(!output_pointer().is_null());
        assert_eq!(output_length(), lock(&OUTPUT).len());
        let message = String::from_utf8(lock(&OUTPUT).clone()).unwrap();
        assert!(message.contains("not the supported Ristar ROM"));
        assert!(lock(&ROM).is_empty());
    }
}
