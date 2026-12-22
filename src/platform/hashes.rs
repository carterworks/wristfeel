//! One line of checksums for a frame, by which two runs are compared.

use crate::vdp_render::Picture;

/// Eight bytes at a time: checksums are a third of a replay's time otherwise.
static TABLES: [[u32; 256]; 8] = tables();

const fn tables() -> [[u32; 256]; 8] {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut sum = byte as u32;
        let mut table = 0;
        while table < 8 {
            let mut bit = 0;
            while bit < 8 {
                sum = (sum >> 1) ^ (0xEDB8_8320 * (sum & 1));
                bit += 1;
            }
            tables[table][byte] = sum;
            table += 1;
        }
        byte += 1;
    }
    tables
}

fn crc32(blocks: impl Iterator<Item = u64>) -> u32 {
    !blocks.fold(!0, |sum, block| {
        let bytes = (block ^ u64::from(sum)).to_le_bytes();
        let from_byte = |place: usize| TABLES[7 - place][usize::from(bytes[place])];
        (0..8).fold(0, |sum, place| sum ^ from_byte(place))
    })
}

fn bytes(bytes: &[u8]) -> impl Iterator<Item = u64> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|block| u64::from_le_bytes(*block))
}

/// The colours and scrolls are summed as the 68000 stores them.
fn words(words: &[u16]) -> impl Iterator<Item = u64> {
    words.as_chunks().0.iter().map(|[a, b, c, d]| {
        [*d, *c, *b, *a]
            .iter()
            .fold(0, |block, word| block << 16 | u64::from(word.swap_bytes()))
    })
}

fn pixels(pixels: &[u32]) -> impl Iterator<Item = u64> {
    let pairs = pixels.as_chunks().0.iter();
    pairs.map(|[first, second]| u64::from(*second) << 32 | u64::from(*first))
}

pub fn line(frame: u32, picture: &Picture, ram: &[u8]) -> String {
    format!(
        "{frame} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x}",
        crc32(pixels(picture.pixels().as_flattened())),
        crc32(bytes(ram)),
        crc32(bytes(&picture.vram)),
        crc32(words(&picture.cram)),
        crc32(words(&picture.vsram)),
        crc32(bytes(&picture.registers)),
    )
}
