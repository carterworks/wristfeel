//! Checks a compiled rewrite: one function, no data of its own, and nothing it calls but the machine.

use anyhow::{Context, Result, ensure};
use regex::Regex;
use ristar_translator::RUST_PREFIX;

const CONSTANT_BYTES: usize = 64;

const MACHINE: &str = " m68k_sync m68k_jump m68k_trap memset memcpy __stack_chk_fail ";
const GAME_MEMORY: &str = " rom rom_size ram io_read8 io_read16 io_write8 io_write16 ";
const HARNESS_MEMORY: &str = " rd8 rd16 rd32 wr8 wr16 wr32 verify_divide_by_zero ";
const SANITIZER: [&str; 6] = [
    "__asan_",
    "___asan_",
    "__ubsan_handle_",
    "__sanitizer_cov_",
    "__start_",
    "__stop_",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Build {
    /// As in the game.
    Game,
    /// With the harness's memory.
    Harness,
    /// The same, with what the sanitizers add.
    Sanitized,
}

impl Build {
    fn may_use(self, symbol: &str) -> bool {
        let memory = match self {
            Build::Game => GAME_MEMORY,
            Build::Harness | Build::Sanitized => HARNESS_MEMORY,
        };
        let word = format!(" {symbol} ");
        MACHINE.contains(&word) || memory.contains(&word) || self.adds(symbol)
    }

    fn adds(self, symbol: &str) -> bool {
        // Unoptimized Rust calls its core library, also when a check fails.
        let is_core = symbol.starts_with("_R") && symbol.contains("_4core");
        let is_added = is_core || SANITIZER.iter().any(|start| symbol.starts_with(start));
        self == Build::Sanitized && is_added
    }
}

const WRITABLE: u64 = 0x1;
const LOADED: u64 = 0x2;
const MERGEABLE: u64 = 0x10;
const SYMBOLS: u32 = 2;
const RELOCATIONS: u32 = 4;
const NO_BYTES: u32 = 8;

struct Section<'a> {
    name: &'a str,
    kind: u32,
    flags: u64,
    link: usize,
    /// The section that relocations are for.
    info: usize,
    entry_size: usize,
    bytes: &'a [u8],
}

const UNDEFINED: usize = 0;

const OBJECT: u8 = 1;
const FUNCTION: u8 = 2;
const SECTION: u8 = 3;
const FILE: u8 = 4;

struct Symbol<'a> {
    name: &'a str,
    is_local: bool,
    kind: u8,
    section: usize,
}

struct Elf<'a> {
    sections: Vec<Section<'a>>,
    symbols: Vec<Symbol<'a>>,
    is_rust: bool,
}

fn field<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N]> {
    let field = bytes.get(at..).and_then(|rest| rest.first_chunk());
    field.copied().context("the object file is cut short")
}

fn half(bytes: &[u8], at: usize) -> Result<usize> {
    Ok(usize::from(u16::from_le_bytes(field(bytes, at)?)))
}

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(field(bytes, at)?))
}

fn long(bytes: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(field(bytes, at)?))
}

fn text(table: &[u8], at: u32) -> Result<&str> {
    let rest = table.get(at as usize..).context("no such name")?;
    let end = rest.iter().position(|byte| *byte == 0);
    Ok(std::str::from_utf8(
        &rest[..end.context("a name without an end")?],
    )?)
}

impl<'a> Elf<'a> {
    fn read(file: &'a [u8], is_rust: bool) -> Result<Elf<'a>> {
        ensure!(
            file.starts_with(b"\x7fELF\x02\x01"),
            "not a little-endian ELF64 object"
        );
        let headers = long(file, 0x28)? as usize;
        let (size, count) = (half(file, 0x3A)?, half(file, 0x3C)?);
        let mut sections = Vec::new();
        for header in (0..count).map(|index| headers + index * size) {
            let kind = word(file, header + 4)?;
            let start = long(file, header + 0x18)? as usize;
            let length = if kind == NO_BYTES {
                0
            } else {
                long(file, header + 0x20)? as usize
            };
            sections.push(Section {
                name: "",
                kind,
                flags: long(file, header + 8)?,
                link: word(file, header + 0x28)? as usize,
                info: word(file, header + 0x2C)? as usize,
                entry_size: long(file, header + 0x38)? as usize,
                bytes: file
                    .get(start..start + length)
                    .context("a section ends after the file")?,
            });
        }
        let names = sections
            .get(half(file, 0x3E)?)
            .context("no section names")?
            .bytes;
        for (index, section) in sections.iter_mut().enumerate() {
            section.name = text(names, word(file, headers + index * size)?)?;
        }
        let mut symbols = Vec::new();
        for table in sections.iter().filter(|section| section.kind == SYMBOLS) {
            let names = sections.get(table.link).context("no symbol names")?.bytes;
            // The first symbol of a table stands for none.
            for entry in table.bytes.as_chunks::<24>().0.iter().skip(1) {
                symbols.push(Symbol {
                    name: text(names, word(entry, 0)?)?,
                    is_local: entry[4] >> 4 == 0,
                    kind: entry[4] & 0xF,
                    section: half(entry, 6)?,
                });
            }
        }
        Ok(Elf {
            sections,
            symbols,
            is_rust,
        })
    }

    /// Rust gives each function a section.
    fn is_code(&self, section: &str) -> bool {
        section == ".text" || self.is_rust && section.starts_with(".text.")
    }

    /// Whether it is a step that the platform offers to hand-written functions, as m68k_hand.h does in C.
    fn is_shared(&self, symbol: &str) -> bool {
        let shared = ["7rewrite3bus", "7rewrite3cpu"];
        self.is_rust && shared.iter().any(|module| symbol.contains(module))
    }

    /// Whether `.rodata` is only tables of the function's own addresses, which a switch becomes.
    fn is_jump_tables(&self, index: usize, table: &Section) -> Result<bool> {
        let mut entries = Vec::new();
        let relocations = self
            .sections
            .iter()
            .filter(|section| section.kind == RELOCATIONS && section.info == index);
        for entry in relocations.flat_map(|section| section.bytes.as_chunks::<24>().0) {
            let info = long(entry, 8)?;
            entries.push((long(entry, 0)? as usize, info as u32, (info >> 32) as usize));
        }
        entries.sort_unstable();
        let width = table.bytes.len() / entries.len().max(1);
        let relocation = match width {
            4 => 2, // R_X86_64_PC32
            8 => 1, // R_X86_64_64
            _ => return Ok(false),
        };
        let is_address = |(index, &(at, kind, symbol)): (usize, &(usize, u32, usize))| {
            // `symbols` leaves out the first.
            let symbol = symbol
                .checked_sub(1)
                .and_then(|symbol| self.symbols.get(symbol));
            let section = symbol.and_then(|symbol| self.sections.get(symbol.section));
            at == index * width
                && kind == relocation
                && section.is_some_and(|section| self.is_code(section.name))
        };
        Ok(width * entries.len() == table.bytes.len()
            && entries.iter().enumerate().all(is_address)
            && table.bytes.iter().all(|byte| *byte == 0))
    }

    fn data_problems(&self) -> Result<Vec<String>> {
        let constants = Regex::new(r"^\.rodata\.cst(4|8|16|32)$")?;
        let strings = Regex::new(r"^\.rodata\.str1\.\d+$")?;
        let mut problems = Vec::new();
        let mut constant_bytes = 0;
        for (index, section) in self.sections.iter().enumerate() {
            let name = section.name;
            if section.flags & LOADED == 0 && section.flags & WRITABLE == 0 {
                continue;
            }
            let is_mergeable = section.flags & MERGEABLE != 0;
            let is_allowed = if let Some(width) = constants.captures(name) {
                constant_bytes += section.bytes.len();
                is_mergeable && section.entry_size.to_string() == width[1]
            } else if strings.is_match(name) {
                // What m68k_divide_by_zero reports.
                is_mergeable && section.bytes == b"division by zero\0"
            } else if name == ".rodata" {
                self.is_jump_tables(index, section)?
            } else {
                section.flags & WRITABLE == 0 && (self.is_code(name) || name == ".eh_frame")
            };
            if !is_allowed {
                problems.push(format!("has data or code of its own in section {name}"));
            }
        }
        if constant_bytes > CONSTANT_BYTES {
            problems.push(format!(
                "has {constant_bytes} bytes of constants, at most {CONSTANT_BYTES}"
            ));
        }
        Ok(problems)
    }

    fn local_problem(&self, symbol: &Symbol) -> Option<String> {
        let section = self.sections.get(symbol.section);
        let section = section.map_or("", |section| section.name);
        let is_label = symbol.name.starts_with(".L");
        let is_allowed = match symbol.kind {
            SECTION | FILE => true,
            FUNCTION => self.is_code(section),
            OBJECT => is_label && section.starts_with(".rodata.str1."),
            _ => is_label && (self.is_code(section) || section.starts_with(".rodata")),
        };
        (!is_allowed).then(|| format!("defines {} in section {section}", symbol.name))
    }
}

/// What the object holds that a rewrite of one function must not.
pub fn problems(file: &[u8], function: &str, build: Build) -> Result<Vec<String>> {
    let elf = Elf::read(file, function.starts_with(RUST_PREFIX))?;
    let is_sanitized = build == Build::Sanitized;
    let mut problems = if is_sanitized {
        Vec::new()
    } else {
        elf.data_problems()?
    };
    let mut is_defined = false;
    for symbol in &elf.symbols {
        let name = symbol.name;
        if symbol.section == UNDEFINED {
            if !name.is_empty() && !build.may_use(name) {
                problems.push(format!("uses {name}"));
            }
        } else if symbol.is_local {
            problems.extend(elf.local_problem(symbol).filter(|_| !is_sanitized));
        } else if name == function && symbol.kind == FUNCTION {
            is_defined = true;
        } else if !build.adds(name) && !elf.is_shared(name) {
            problems.push(format!("defines {name}, which is not static"));
        }
    }
    if !is_defined {
        problems.push(format!("does not define {function}"));
    }
    Ok(problems)
}
