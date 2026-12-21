//! From the player's ROM to the game's WebAssembly module, in one call.
//!
//! This is what the web page runs, compiled to `wasm32-unknown-unknown`: it extracts the
//! code the game unpacks to RAM, translates the 68000 and Z80 programs to C in memory and
//! lowers that C to the side module the platform's main module loads
//! (`docs/notes/wasm_output.md`). The module is byte for byte the one the command line
//! tools build from the same ROM. The crate embeds the analysis database and the platform
//! headers, never anything copied from the ROM.
//!
//! [`browser`] holds the functions the page calls.

#![warn(missing_docs)]

pub mod browser;

use m68k_analysis::Db;
use m68k_core::{Image, ImageError};
use m68k_translate::{PcHighs, read_replacements, translate};
use thiserror::Error;
use wasm_emit::{GeneratedC, PLATFORM_EXPORTS, emit_side_module};
use z80::sha1::sha1_hex;
use z80::translate as z80_translate;

/// The SHA-1 of the one supported dump: Ristar (USA, Europe) (August 1994).
pub const SUPPORTED_ROM_SHA1: &str = "cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7";

const DRIVER_UNIT: &str = "z80_driver.c";
/// The opcode timing table is the same for every ROM and is linked into the main module.
const MAIN_MODULE_UNIT: &str = "gen_cycles.c";

/// Why a ROM did not become a game module.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum GameModuleError {
    /// The file is not the supported dump.
    #[error(
        "this file is not the supported Ristar ROM (SHA-1 {actual}, expected {SUPPORTED_ROM_SHA1})"
    )]
    WrongRom {
        /// The SHA-1 of the file given.
        actual: String,
    },
    /// The ROM does not fit the 68000 image.
    #[error("loading the ROM: {0}")]
    Image(#[from] ImageError),
    /// The code unpacked to RAM could not be extracted.
    #[error("unpacking the code that runs from RAM: {0}")]
    RamCode(#[from] ramcode::RamCodeError),
    /// The 68000 program could not be translated.
    #[error("translating the 68000 program: {0}")]
    M68k(#[from] m68k_translate::TranslateError),
    /// The Z80 program could not be translated.
    #[error("translating the Z80 program: {0}")]
    Z80(#[from] z80_translate::TranslateError),
    /// The generated C could not be lowered to WebAssembly.
    #[error("writing the WebAssembly module: {0}")]
    Emit(#[from] wasm_emit::Error),
}

/// The texts a translation reads beside the ROM, by the file each comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Database<'a> {
    /// `db/entries.txt`.
    pub entries: &'a str,
    /// `db/indirect.txt`.
    pub indirect: &'a str,
    /// `db/indirect_sites.txt`.
    pub indirect_sites: &'a str,
    /// `db/names.json`.
    pub names: &'a str,
    /// `db/ramcode.txt`.
    pub ramcode: &'a str,
    /// `src/game/replacements.txt`.
    pub replacements: &'a str,
    /// `db/z80/image.txt`.
    pub z80_image: &'a str,
    /// `db/z80/entries.txt`.
    pub z80_entries: &'a str,
    /// `db/z80/selfmod.txt`.
    pub z80_selfmod: &'a str,
}

/// The project's own database, for the supported ROM.
pub const RISTAR: Database<'static> = Database {
    entries: include_str!("../../../db/entries.txt"),
    indirect: include_str!("../../../db/indirect.txt"),
    indirect_sites: include_str!("../../../db/indirect_sites.txt"),
    names: include_str!("../../../db/names.json"),
    ramcode: include_str!("../../../db/ramcode.txt"),
    replacements: include_str!("../../../src/game/replacements.txt"),
    z80_image: include_str!("../../../db/z80/image.txt"),
    z80_entries: include_str!("../../../db/z80/entries.txt"),
    z80_selfmod: include_str!("../../../db/z80/selfmod.txt"),
};

const PLATFORM_HEADERS: [(&str, &str); 3] = [
    ("m68k.h", include_str!("../../../src/platform/m68k.h")),
    ("bus.h", include_str!("../../../src/platform/bus.h")),
    ("z80.h", include_str!("../../../src/platform/z80.h")),
];

/// Translates the supported ROM to the game's side module.
///
/// # Errors
///
/// [`GameModuleError::WrongRom`] for any other file; the other variants would mean that
/// the embedded database does not fit the ROM it was made for.
///
/// ```
/// use game_module::{GameModuleError, ristar_module};
///
/// let error = ristar_module(b"not the ROM").unwrap_err();
/// assert!(matches!(error, GameModuleError::WrongRom { .. }));
/// ```
pub fn ristar_module(rom: &[u8]) -> Result<Vec<u8>, GameModuleError> {
    let actual = sha1_hex(rom);
    if actual != SUPPORTED_ROM_SHA1 {
        return Err(GameModuleError::WrongRom { actual });
    }
    side_module(rom, &RISTAR)
}

/// Translates `rom` with `database` to a side module that exports
/// [`wasm_emit::PLATFORM_EXPORTS`].
///
/// # Errors
///
/// The error of the first step that fails.
pub fn side_module(rom: &[u8], database: &Database<'_>) -> Result<Vec<u8>, GameModuleError> {
    let mut sources = GeneratedC::new();
    for (name, text) in PLATFORM_HEADERS {
        sources.add_header(name, text);
    }
    for symbol in PLATFORM_EXPORTS {
        sources.add_export(symbol);
    }
    add_m68k_program(&mut sources, rom, database)?;
    sources.add_unit(DRIVER_UNIT, z80_driver(rom, database)?);
    Ok(emit_side_module(&sources)?)
}

fn add_m68k_program(
    sources: &mut GeneratedC,
    rom: &[u8],
    database: &Database<'_>,
) -> Result<(), GameModuleError> {
    let mut image = Image::from_rom(rom)?;
    for block in ramcode::read_blocks(database.ramcode, "db/ramcode.txt")? {
        let (code, _) = ramcode::decompress_block(rom, &block)?;
        // A destination is a 24-bit bus address, so the mask loses nothing.
        let base = (block.dest() & 0xFF_FFFF) as i64;
        image.add_segment(base, &code, block.name())?;
    }
    let replacements = read_replacements(
        "src/game/replacements.txt",
        Some(database.replacements),
        &image,
        true,
    )?;
    let db = Db {
        dir: "db".to_string(),
        entries: Some(database.entries.to_string()),
        indirect: Some(database.indirect.to_string()),
        indirect_sites: Some(database.indirect_sites.to_string()),
        names: Some(database.names.to_string()),
    };
    let game = translate(image, &PcHighs::new(), &replacements, &db)?.game;
    sources.add_header(game.header.name(), game.header.contents());
    // Name order, the order the command line tool links a directory in.
    let mut units: Vec<_> = game
        .function_files
        .iter()
        .chain(&game.support)
        .filter(|file| file.name().ends_with(".c") && file.name() != MAIN_MODULE_UNIT)
        .collect();
    units.sort_by_key(|file| file.name());
    for file in units {
        sources.add_unit(file.name(), file.contents());
    }
    Ok(())
}

fn z80_driver(rom: &[u8], database: &Database<'_>) -> Result<String, GameModuleError> {
    let line = z80_translate::parse_image_txt(database.z80_image, "db/z80/image.txt")?;
    let image = z80_translate::extract_image(rom, &line)?;
    let entries = z80_translate::parse_entries(database.z80_entries, "db/z80/entries.txt")?;
    let ranges = z80_translate::parse_selfmod(database.z80_selfmod, "db/z80/selfmod.txt")?;
    // A Z80 address has 16 bits, so the mask loses nothing.
    let base = (line.base() & 0xFFFF) as i64;
    let entries = z80_translate::entries_as_addresses(&entries)?;
    let analysis =
        z80::analyze(&image, base, &entries, None).map_err(z80_translate::TranslateError::from)?;
    z80_translate::validate_selfmod(&analysis, &ranges)?;
    Ok(z80_translate::generate_driver(
        &analysis,
        &ranges,
        line.base(),
    )?)
}

#[cfg(test)]
mod tests {
    use wasm_emit::validate_side_module;

    use super::*;

    const Z80_IMAGE_AT: usize = 0x300;
    const Z80_HALT_LOOP: [u8; 4] = [0x00, 0x76, 0x18, 0xFD];
    const RAM_CODE_AT: usize = 0x380;
    /// Two literal bytes, an RTS, then the end word.
    const PACKED_RTS: [u8; 5] = [0b1101_0000, 0x4E, 0x75, 0x00, 0x00];

    /// Every vector leads to an RTS and one RTS is packed for RAM; the Z80 program is NOP, HALT, JR to the HALT.
    fn crafted_rom() -> Vec<u8> {
        let mut rom = vec![0u8; 0x400];
        for vector in (4..0x100).step_by(4) {
            rom[vector..vector + 4].copy_from_slice(&0x200u32.to_be_bytes());
        }
        rom[0x200..0x202].copy_from_slice(&[0x4E, 0x75]);
        rom[Z80_IMAGE_AT..Z80_IMAGE_AT + 4].copy_from_slice(&Z80_HALT_LOOP);
        rom[RAM_CODE_AT..RAM_CODE_AT + 5].copy_from_slice(&PACKED_RTS);
        rom
    }

    fn crafted_module(rom: &[u8], z80_image: &str) -> Result<Vec<u8>, GameModuleError> {
        side_module(
            rom,
            &Database {
                entries: "",
                indirect: "",
                indirect_sites: "",
                names: "{\"functions\": {}, \"ram\": {}}",
                ramcode: "000380 FF9000 2 packed\n",
                replacements: "",
                z80_image,
                z80_entries: "0000 start\n",
                z80_selfmod: "",
            },
        )
    }

    fn z80_image_line(sha1: &str) -> String {
        format!("{Z80_IMAGE_AT:06X} 0000 0004 {sha1} driver\n")
    }

    #[test]
    fn a_crafted_rom_becomes_a_valid_module() {
        let rom = crafted_rom();

        let module = crafted_module(&rom, &z80_image_line(&sha1_hex(&Z80_HALT_LOOP))).unwrap();

        validate_side_module(&module).unwrap();
    }

    #[test]
    fn a_failing_step_is_named() {
        let rom = crafted_rom();

        let error = crafted_module(&rom, &z80_image_line(&"0".repeat(40))).unwrap_err();

        assert!(matches!(error, GameModuleError::Z80(_)), "{error}");
        assert!(
            error
                .to_string()
                .starts_with("translating the Z80 program: ")
        );
    }

    #[test]
    fn any_other_file_is_the_wrong_rom() {
        let error = ristar_module(&crafted_rom()).unwrap_err();

        assert!(matches!(error, GameModuleError::WrongRom { .. }));
        assert!(error.to_string().contains(SUPPORTED_ROM_SHA1));
    }
}
