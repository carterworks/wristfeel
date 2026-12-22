use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

/// What is known about the ROM beyond its bytes: the files of `db/` and the list of
/// hand-written functions.
pub struct Database {
    pub entries: String,
    pub indirect: String,
    pub tables: String,
    pub unproven: String,
    pub ramcode: String,
    pub replacements: String,
    pub z80_image: String,
    pub z80_entries: String,
    pub z80_selfmod: String,
}

impl Database {
    pub fn embedded() -> Database {
        Database {
            entries: include_str!("../../db/entries.txt").into(),
            indirect: include_str!("../../db/indirect.txt").into(),
            tables: include_str!("../../db/tables.txt").into(),
            unproven: include_str!("../../db/unproven.txt").into(),
            ramcode: include_str!("../../db/ramcode.txt").into(),
            replacements: include_str!("../../src/game/replacements.txt").into(),
            z80_image: include_str!("../../db/z80/image.txt").into(),
            z80_entries: include_str!("../../db/z80/entries.txt").into(),
            z80_selfmod: include_str!("../../db/z80/selfmod.txt").into(),
        }
    }

    pub fn from_repository(root: &Path) -> Result<Database> {
        let read =
            |name: &str| fs::read_to_string(root.join(name)).with_context(|| name.to_string());
        Ok(Database {
            entries: read("db/entries.txt")?,
            indirect: read("db/indirect.txt")?,
            tables: read("db/tables.txt")?,
            unproven: read("db/unproven.txt")?,
            ramcode: read("db/ramcode.txt")?,
            replacements: read("src/game/replacements.txt")?,
            z80_image: read("db/z80/image.txt")?,
            z80_entries: read("db/z80/entries.txt")?,
            z80_selfmod: read("db/z80/selfmod.txt")?,
        })
    }
}
