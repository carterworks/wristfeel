//! Small 68000 images for the unit tests, after `tools/analyze.py`'s
//! self-test builders.

use m68k_core::Image;

use crate::analysis::{Analysis, Db, analyze};

pub const RTS: [u8; 2] = [0x4E, 0x75];
pub const RTE: [u8; 2] = [0x4E, 0x73];
pub const NOP: [u8; 2] = [0x4E, 0x71];
pub const JMP_A0: [u8; 2] = [0x4E, 0xD0];
pub const JSR_A0: [u8; 2] = [0x4E, 0x90];
pub const JMP_A1: [u8; 2] = [0x4E, 0xD1];
pub const JSR_A1: [u8; 2] = [0x4E, 0x91];
pub const MOVEA_INDEX_A1: [u8; 4] = [0x22, 0x71, 0x00, 0x00];
pub const MOVE_W_INDEX_D0: [u8; 4] = [0x30, 0x31, 0x00, 0x00];
pub const ADDA_W_INDEX_A1: [u8; 4] = [0xD2, 0xF1, 0x00, 0x00];
pub const ADDA_L_D0_A1: [u8; 2] = [0xD3, 0xC0];
pub const ADD_W_D0: [u8; 2] = [0xD0, 0x40];
pub const LSL_W_1_D0: [u8; 2] = [0xE3, 0x48];
pub const MOVEQ_D0: [u8; 2] = [0x70, 0x00];
pub const MOVE_B_A0_D0: [u8; 2] = [0x10, 0x10];

pub fn concat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

pub fn long(value: u32) -> [u8; 4] {
    value.to_be_bytes()
}

pub fn lea_a1(target: u32) -> Vec<u8> {
    concat(&[&[0x43, 0xF9], &long(target)])
}

pub fn jsr(target: u32) -> Vec<u8> {
    concat(&[&[0x4E, 0xB9], &long(target)])
}

pub fn jmp(target: u32) -> Vec<u8> {
    concat(&[&[0x4E, 0xF9], &long(target)])
}

pub fn pc_jump(addr: i64, base: i64) -> Vec<u8> {
    let displacement = base - (addr + 2);
    assert!((-128..=127).contains(&displacement));
    vec![0x4E, 0xFB, 0x00, (displacement & 0xFF) as u8]
}

pub fn dispatch_x4() -> Vec<u8> {
    concat(&[&MOVEQ_D0, &MOVE_B_A0_D0, &ADD_W_D0, &ADD_W_D0])
}

pub fn bra_s_to(addr: i64, target: i64) -> Vec<u8> {
    vec![0x60, ((target - (addr + 2)) & 0xFF) as u8]
}

pub fn bra_w(addr: i64, target: i64) -> Vec<u8> {
    let displacement = ((target - (addr + 2)) & 0xFFFF) as u16;
    concat(&[&[0x60, 0x00], &displacement.to_be_bytes()])
}

/// A 4 KiB ROM of `bra *` with the reset vector at 0x200, every other vector
/// at an `rte` at 0x100, the `vectors` overrides, and `chunks` written over it.
pub fn build_with_vectors(chunks: &[(usize, Vec<u8>)], vectors: &[(usize, u32)]) -> Image {
    let size = 0x1000;
    let mut data: Vec<u8> = [0x60, 0xFE].repeat(size / 2);
    data[0..4].copy_from_slice(&long(0xFF_FE00));
    data[4..8].copy_from_slice(&long(0x200));
    for offset in (8..0x100).step_by(4) {
        data[offset..offset + 4].copy_from_slice(&long(0x100));
    }
    for &(offset, target) in vectors {
        data[offset..offset + 4].copy_from_slice(&long(target));
    }
    data[0x100..0x102].copy_from_slice(&RTE);
    for (addr, chunk) in chunks {
        data[*addr..*addr + chunk.len()].copy_from_slice(chunk);
    }
    let mut image = Image::new();
    image
        .add_segment(0, &data, "rom")
        .expect("a 4 KiB segment at 0 fits");
    image
}

pub fn build(chunks: &[(usize, Vec<u8>)]) -> Image {
    build_with_vectors(chunks, &[])
}

/// A database of `entries.txt` and `indirect.txt` text and the members of
/// `names.json`'s `functions` object.
pub fn db(entries: &str, edges: &str, names: &str) -> Db {
    Db {
        dir: "db".to_string(),
        entries: Some(entries.to_string()),
        indirect: Some(edges.to_string()),
        indirect_sites: None,
        names: Some(format!("{{\"functions\": {{{names}}}, \"ram\": {{}}}}")),
    }
}

pub fn analyze_plain(image: Image) -> Analysis {
    analyze(image, Some(&db("", "", ""))).expect("an empty database is valid")
}

/// Addresses of the object-script interpreter image.
pub struct Interpreter {
    pub image: Image,
    pub site: i64,
    pub scripts: i64,
    pub block: i64,
    pub master: i64,
}

/// An 8 KiB image holding the parity check's tiny object-script interpreter
/// (`assemble_interpreter` in tests/translator/check_m68k_analysis.py).
pub fn interpreter_image() -> Interpreter {
    let mut data: Vec<u8> = [0x60, 0xFE].repeat(0x1000);
    let mut put = |addr: i64, words: &[i64]| {
        for (index, word) in words.iter().enumerate() {
            let at = addr as usize + 2 * index;
            data[at..at + 2].copy_from_slice(&((word & 0xFFFF) as u16).to_be_bytes());
        }
    };
    let site = 0x1000;
    let scripts = 0x1100;
    let table = site + 0x12;
    let resume = site + 4;
    put(site, &[0x4EFB, 0x1000 | (table - (site + 2))]);
    put(resume, &[0x4E71, 0x6000, site - (resume + 4)]);
    let handlers = [
        site + 0x40,
        site + 0x50,
        site + 0x60,
        site + 0x70,
        site + 0x80,
        site + 0xA0,
    ];
    for (index, &handler) in handlers.iter().enumerate() {
        let slot = table + 4 * index as i64;
        put(slot, &[0x6000, handler - (slot + 2)]);
    }
    put(table + 4 * handlers.len() as i64, &[0x4E75]);
    let bra_resume = |from: i64| [0x6000, resume - (from + 2)];
    put(handlers[0], &bra_resume(handlers[0]));
    put(handlers[1], &[0x101A]);
    put(handlers[1] + 2, &bra_resume(handlers[1] + 2));
    put(handlers[2], &[0x4E92, 0x4E75]);
    put(handlers[3], &[0x3012, 0xD4C0]);
    put(handlers[3] + 4, &bra_resume(handlers[3] + 4));
    put(handlers[4], &[0x3012, 0xD08A, 0x2140, 0x0024, 0x548A]);
    put(handlers[4] + 10, &bra_resume(handlers[4] + 10));
    put(handlers[5], &[0x101A, 0x4A00, 0x6B04]);
    put(handlers[5] + 6, &bra_resume(handlers[5] + 6));
    put(handlers[5] + 10, &[0x4E75]);
    let block = scripts + 0x100;
    let master = scripts + 0x200;
    put(master, &[block - master]);
    let script = [0x04, 0x55, 0x10, 0x00, 0x20, 0x14, 0x00, 0x0C, 0x00, 0x10];
    let at = |addr: i64| addr as usize;
    data[at(scripts)..at(scripts) + script.len()].copy_from_slice(&script);
    data[at(scripts + 0x18)] = 0x08;
    data[at(scripts + 0x30)] = 0x14;
    data[at(scripts + 0x31)] = 0x80;
    data[at(block)..at(block) + 6].copy_from_slice(&[0x00, 0x01, 0x00, 0x10, 0x00, 0x20]);
    data[at(block + 0x10)..at(block + 0x14)].copy_from_slice(&[0x00, 0x00, 0x04, 0x00]);
    data[at(block + 0x20)] = 0x08;
    let mut image = Image::new();
    image
        .add_segment(0, &data, "rom")
        .expect("an 8 KiB segment at 0 fits");
    Interpreter {
        image,
        site,
        scripts,
        block,
        master,
    }
}
