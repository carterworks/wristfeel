//! Translates the player's ROM into the WebAssembly module the web page loads. The page calls the
//! functions at the end on plain integers, so it needs no generated glue code.

use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Result, ensure};

use crate::database::Database;
use crate::m68k_translate::translate;
use crate::sha1::sha1_hex;
use crate::wasm_emit::{GeneratedC, PLATFORM_EXPORTS, emit_side_module};
use crate::z80;

const SUPPORTED_ROM_SHA1: &str = "cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7";
/// The platform module links this file itself.
const MAIN_MODULE_UNIT: &str = "gen_cycles.c";
const PLATFORM_HEADERS: [(&str, &str); 3] = [
    ("m68k.h", include_str!("../../src/platform/m68k.h")),
    ("bus.h", include_str!("../../src/platform/bus.h")),
    ("z80.h", include_str!("../../src/platform/z80.h")),
];

pub fn side_module(rom: &[u8], database: &Database) -> Result<Vec<u8>> {
    let mut sources = GeneratedC::new();
    for (name, text) in PLATFORM_HEADERS {
        sources.add_header(name, text);
    }
    for symbol in PLATFORM_EXPORTS {
        sources.add_export(symbol);
    }
    for (name, contents) in translate(rom, database, false)?.files {
        if name.ends_with(".h") {
            sources.add_header(name, contents);
        } else if name.ends_with(".c") && name != MAIN_MODULE_UNIT {
            sources.add_unit(name, contents);
        }
    }
    sources.add_unit("z80_driver.c", z80::driver_source(rom, database)?);
    Ok(emit_side_module(&sources)?)
}

fn ristar_module(rom: &[u8]) -> Result<Vec<u8>> {
    let actual = sha1_hex(rom);
    ensure!(
        actual == SUPPORTED_ROM_SHA1,
        "this file is not the supported Ristar ROM (SHA-1 {actual}, expected {SUPPORTED_ROM_SHA1})"
    );
    side_module(rom, &Database::embedded())
}

static ROM: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static OUTPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

const TRANSLATED: i32 = 0;
const FAILED: i32 = 1;

fn lock(buffer: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    buffer.lock().unwrap_or_else(PoisonError::into_inner)
}

#[unsafe(no_mangle)]
pub extern "C" fn rom_buffer(length: usize) -> *mut u8 {
    let mut rom = lock(&ROM);
    *rom = vec![0; length];
    rom.as_mut_ptr()
}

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

#[unsafe(no_mangle)]
pub extern "C" fn output_pointer() -> *const u8 {
    lock(&OUTPUT).as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn output_length() -> usize {
    lock(&OUTPUT).len()
}
