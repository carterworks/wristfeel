//! `ristar-opcode-cycles`: prints `gen_cycles.c`, the 68000 opcode timing table.
//!
//! The table is the same for every ROM, so the web page's platform module, which links
//! it, can be built where there is no ROM.

use std::io::{self, Write};

fn main() -> io::Result<()> {
    io::stdout().write_all(m68k_translate::translate::cycles().contents().as_bytes())
}
