//! Decompressor for the code blocks the game expands into work RAM
//! (tools/ramcode.py).
//!
//! The compressed stream is a bit stream read most significant bit first; each
//! byte supplies eight bits and a new byte is fetched when it runs out.  Tokens:
//!
//!   1        literal: the next byte is copied to the output.
//!   0 1      back-reference: the next two bytes b1,b2 form the word b1 | b2<<8.
//!            A zero word ends the block.  The word's bits 3..15 give the
//!            distance behind the output pointer as 8192 - (word >> 3), so
//!            1..8192 bytes.  The low three bits are a length code: nonzero
//!            means code + 2 bytes, zero means one more byte follows and the
//!            length is byte + 1, so the two forms cover 3..9 and 1..256 bytes.
//!   0 0      short back-reference: two more bits (most significant first) are
//!            the length code and the next byte is the distance subtracted from
//!            256.  Length is code + 2 (2..5 bytes), distance 1..256.
//!
//! Bytes are always read straight from the stream, so a token's operand bytes
//! are consumed outside the bit reservoir.  Copies run byte by byte and may
//! overlap the output, which is how a run repeats bytes it is still producing.
//! The zero word that terminates the block is part of the consumed input.

use z80::pycompat::{Uncaught, hex, parse_int, path_join, split, strip, universal_lines};

/// The size of Z80 work RAM: a `--check-against` reference of this size is a
/// RAM dump compared at the block's destination.
pub const WORK_RAM_SIZE: usize = 0x10000;

/// How ramcode.py fails.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RamCodeError {
    /// An error ramcode.py catches and prints after `ramcode: error: `.
    #[error("{0}")]
    Error(String),
    /// An exception ramcode.py does not catch.
    #[error(transparent)]
    Uncaught(#[from] Uncaught),
}

/// One line of the block list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    source: i128,
    dest: i128,
    size: i128,
    name: String,
}

impl Block {
    /// The ROM offset of the compressed stream.
    pub fn source(&self) -> i128 {
        self.source
    }

    /// The RAM address the game decompresses the block to.
    pub fn dest(&self) -> i128 {
        self.dest
    }

    /// The decompressed size the list gives.
    pub fn size(&self) -> i128 {
        self.size
    }

    /// The block's name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

struct BitReader<'a> {
    rom: &'a [u8],
    position: i128,
    byte_value: u8,
    bits_left: u32,
}

impl BitReader<'_> {
    fn new(rom: &[u8], position: i128) -> BitReader<'_> {
        BitReader {
            rom,
            position,
            byte_value: 0,
            bits_left: 0,
        }
    }

    /// `rom[position]`, negative positions counting from the end as Python's do.
    fn next_byte(&mut self) -> Result<u8, RamCodeError> {
        let length = self.rom.len() as i128;
        if self.position >= length {
            return Err(RamCodeError::Error(
                "compressed stream runs past the end of the ROM".to_string(),
            ));
        }
        let index = if self.position < 0 {
            self.position + length
        } else {
            self.position
        };
        if index < 0 {
            return Err(RamCodeError::Uncaught(Uncaught::new(
                "IndexError",
                "index out of range".to_string(),
            )));
        }
        self.position += 1;
        Ok(self.rom[index as usize])
    }

    fn bit(&mut self) -> Result<u8, RamCodeError> {
        if self.bits_left == 0 {
            self.byte_value = self.next_byte()?;
            self.bits_left = 8;
        }
        self.bits_left -= 1;
        Ok((self.byte_value >> self.bits_left) & 1)
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// The blocks of a list file's text; `path` is how messages name the file.
///
/// # Errors
///
/// [`RamCodeError::Error`] for a malformed line or a list with no block.
pub fn read_blocks(text: &str, path: &str) -> Result<Vec<Block>, RamCodeError> {
    let mut blocks = Vec::new();
    for (index, line) in universal_lines(text).into_iter().enumerate() {
        let number = index + 1;
        let line = strip(line.split('#').next().unwrap_or(""));
        if line.is_empty() {
            continue;
        }
        let fields = split(line);
        if fields.len() != 4 {
            return Err(RamCodeError::Error(format!(
                "{path}:{number}: expected 4 fields, got {}",
                fields.len()
            )));
        }
        let parsed = (|| {
            Ok::<_, Uncaught>((
                parse_int(fields[0], 16)?,
                parse_int(fields[1], 16)?,
                parse_int(fields[2], 10)?,
            ))
        })();
        let Ok((source, dest, size)) = parsed else {
            return Err(RamCodeError::Error(format!(
                "{path}:{number}: addresses must be hex and size decimal"
            )));
        };
        let name = fields[3];
        if !valid_name(name) {
            return Err(RamCodeError::Error(format!(
                "{path}:{number}: invalid block name '{name}'"
            )));
        }
        if size <= 0 {
            return Err(RamCodeError::Error(format!(
                "{path}:{number}: size must be positive"
            )));
        }
        blocks.push(Block {
            source,
            dest,
            size,
            name: name.to_string(),
        });
    }
    if blocks.is_empty() {
        return Err(RamCodeError::Error(format!("{path}: no blocks")));
    }
    Ok(blocks)
}

/// The bytes of the stream at ROM offset `source`, and the number of
/// compressed bytes consumed, end word included.
///
/// # Errors
///
/// [`RamCodeError::Error`] for a stream that runs past the ROM or refers
/// before the start of the output; an uncaught `IndexError` for a negative
/// offset before the start of the ROM.
pub fn decompress(rom: &[u8], source: i128) -> Result<(Vec<u8>, i128), RamCodeError> {
    let mut reader = BitReader::new(rom, source);
    let mut out: Vec<u8> = Vec::new();
    loop {
        if reader.bit()? == 1 {
            out.push(reader.next_byte()?);
            continue;
        }
        let distance;
        let length;
        if reader.bit()? == 1 {
            let low = reader.next_byte()? as usize;
            let high = reader.next_byte()? as usize;
            let word = (high << 8) | low;
            if word == 0 {
                return Ok((out, reader.position - source));
            }
            distance = 8192 - (word >> 3);
            let code = word & 7;
            length = if code != 0 {
                code + 2
            } else {
                reader.next_byte()? as usize + 1
            };
        } else {
            let mut code = 0;
            for _ in 0..2 {
                code = (code << 1) | reader.bit()? as usize;
            }
            distance = 256 - reader.next_byte()? as usize;
            length = code + 2;
        }
        if distance > out.len() {
            return Err(RamCodeError::Error(format!(
                "back-reference {distance} bytes back at output offset {}",
                out.len()
            )));
        }
        let start = out.len() - distance;
        for index in 0..length {
            out.push(out[start + index]);
        }
    }
}

/// The block called `name`.
///
/// # Errors
///
/// [`RamCodeError::Error`] when no block has that name.
pub fn block_named<'a>(blocks: &'a [Block], name: &str) -> Result<&'a Block, RamCodeError> {
    blocks
        .iter()
        .find(|block| block.name == name)
        .ok_or_else(|| RamCodeError::Error(format!("no block named '{name}' in the list")))
}

/// A block's bytes and consumed length, checked against the size the list
/// gives.
///
/// # Errors
///
/// As [`decompress`], and [`RamCodeError::Error`] for a size mismatch.
pub fn decompress_block(rom: &[u8], block: &Block) -> Result<(Vec<u8>, i128), RamCodeError> {
    let (data, consumed) = decompress(rom, block.source)?;
    if data.len() as i128 != block.size {
        return Err(RamCodeError::Error(format!(
            "{}: ROM {} decompressed to {} bytes, the list says {}",
            block.name,
            hex(block.source, 6),
            data.len(),
            block.size
        )));
    }
    Ok((data, consumed))
}

/// Where extraction writes a block: `<out_dir>/ramcode_<name>.bin`.
pub fn output_path(out_dir: &str, block: &Block) -> String {
    path_join(out_dir, &format!("ramcode_{}.bin", block.name))
}

/// The line extraction prints for a block written to `path`.
pub fn extract_line(block: &Block, data: &[u8], consumed: i128, path: &str) -> String {
    format!(
        "ramcode {}: size={} compressed={consumed} -> {path}\n",
        block.name,
        data.len()
    )
}

/// The check line and exit code of `--check-against`: a reference the size of
/// work RAM is compared at the block's destination, anything else whole.
pub fn compare_reference(block: &Block, data: &[u8], reference: &[u8]) -> (String, u8) {
    let compared = if reference.len() == WORK_RAM_SIZE {
        let offset = (block.dest & 0xFFFF) as usize;
        &reference[offset.min(reference.len())..(offset + data.len()).min(reference.len())]
    } else {
        reference
    };
    let equal = compared == data;
    (
        format!(
            "ramcode {}: size={} equal={}\n",
            block.name,
            data.len(),
            if equal { "yes" } else { "no" }
        ),
        if equal { 0 } else { 1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_block(line: &str) -> Block {
        let blocks = read_blocks(line, "list").unwrap();
        assert_eq!(blocks.len(), 1);
        blocks[0].clone()
    }

    #[test]
    fn literals_then_end_word() {
        // Arrange
        let stream = [0b1101_0000, 0xAA, 0xBB, 0x00, 0x00];

        // Act
        let (data, consumed) = decompress(&stream, 0).unwrap();

        // Assert
        assert_eq!(data, vec![0xAA, 0xBB]);
        assert_eq!(consumed, 5);
    }

    #[test]
    fn short_back_reference_repeats_output() {
        // Arrange
        let stream = [0b1001_0010, 0x41, 0xFF, 0x00, 0x00];

        // Act
        let (data, _) = decompress(&stream, 0).unwrap();

        // Assert
        assert_eq!(data, vec![0x41; 5]);
    }

    #[test]
    fn long_back_references_use_the_word_or_an_extra_byte() {
        // Arrange
        let coded = [0xA8, 0x41, 0xFB, 0xFF, 0x00, 0x00];
        let extended = [0xA8, 0x41, 0xF8, 0xFF, 0x09, 0x00, 0x00];

        // Act
        let coded = decompress(&coded, 0).unwrap();
        let extended = decompress(&extended, 0).unwrap();

        // Assert
        assert_eq!(coded, (vec![0x41; 6], 6));
        assert_eq!(extended, (vec![0x41; 11], 7));
    }

    #[test]
    fn decompress_errors_match_python() {
        // Arrange
        let past_the_end = [0x80];
        let before_the_output = [0x00, 0xFF];

        // Act
        let past_the_end = decompress(&past_the_end, 0).unwrap_err();
        let before_the_output = decompress(&before_the_output, 0).unwrap_err();
        let before_the_rom = decompress(&[0x80, 0x41], -10).unwrap_err();

        // Assert
        assert_eq!(
            past_the_end.to_string(),
            "compressed stream runs past the end of the ROM"
        );
        assert_eq!(
            before_the_output.to_string(),
            "back-reference 1 bytes back at output offset 0"
        );
        assert_eq!(
            before_the_rom,
            RamCodeError::Uncaught(Uncaught::new(
                "IndexError",
                "index out of range".to_string()
            ))
        );
    }

    #[test]
    fn negative_sources_count_from_the_end_of_the_rom() {
        // Arrange
        let rom = [0x00, 0xD0, 0x41, 0x42, 0x00, 0x00];

        // Act
        let result = decompress(&rom, -5).unwrap();

        // Assert
        assert_eq!(result, (vec![0x41, 0x42], 5));
    }

    #[test]
    fn read_blocks_parses_fields_and_skips_comments() {
        // Arrange
        let text = "# blocks\n\n01A0 FF8000 37 sound_code  # trailing\n";

        // Act
        let block = one_block(text);

        // Assert
        assert_eq!(block.source(), 0x01A0);
        assert_eq!(block.dest(), 0xFF8000);
        assert_eq!(block.size(), 37);
        assert_eq!(block.name(), "sound_code");
    }

    #[test]
    fn read_blocks_errors_match_python() {
        // Arrange
        let cases = [
            ("1 2 3\n", "l:1: expected 4 fields, got 3"),
            ("x 2 3 n\n", "l:1: addresses must be hex and size decimal"),
            ("1 2 3 Bad\n", "l:1: invalid block name 'Bad'"),
            ("\n1 2 0 n\n", "l:2: size must be positive"),
            ("# only\n", "l: no blocks"),
        ];

        // Act
        let messages: Vec<String> = cases
            .iter()
            .map(|(text, _)| read_blocks(text, "l").unwrap_err().to_string())
            .collect();

        // Assert
        let expected: Vec<&str> = cases.iter().map(|(_, message)| *message).collect();
        assert_eq!(messages, expected);
    }

    #[test]
    fn block_named_finds_or_names_the_missing_block() {
        // Arrange
        let blocks = read_blocks("0 0 1 first\n0 0 1 second\n", "l").unwrap();

        // Act
        let found = block_named(&blocks, "second").unwrap();
        let missing = block_named(&blocks, "third").unwrap_err();

        // Assert
        assert_eq!(found.name(), "second");
        assert_eq!(missing.to_string(), "no block named 'third' in the list");
    }

    #[test]
    fn decompress_block_checks_the_listed_size() {
        // Arrange
        let rom = [0b1101_0000, 0xAA, 0xBB, 0x00, 0x00];
        let right = one_block("0 8000 2 two\n");
        let wrong = one_block("0 8000 3 three\n");

        // Act
        let right = decompress_block(&rom, &right).unwrap();
        let wrong = decompress_block(&rom, &wrong).unwrap_err();

        // Assert
        assert_eq!(right, (vec![0xAA, 0xBB], 5));
        assert_eq!(
            wrong.to_string(),
            "three: ROM 000000 decompressed to 2 bytes, the list says 3"
        );
    }

    #[test]
    fn output_path_and_extract_line_name_the_block() {
        // Arrange
        let block = one_block("10 8000 2 two\n");

        // Act
        let path = output_path("out", &block);
        let line = extract_line(&block, &[1, 2], 5, &path);

        // Assert
        assert_eq!(path, "out/ramcode_two.bin");
        assert_eq!(
            line,
            "ramcode two: size=2 compressed=5 -> out/ramcode_two.bin\n"
        );
    }

    #[test]
    fn compare_reference_reads_ram_dumps_at_the_destination() {
        // Arrange
        let block = one_block("0 FF8010 2 two\n");
        let mut ram = vec![0u8; WORK_RAM_SIZE];
        ram[0x8010] = 7;
        ram[0x8011] = 9;

        // Act
        let in_ram = compare_reference(&block, &[7, 9], &ram);
        let whole = compare_reference(&block, &[7, 9], &[7, 9]);
        let differs = compare_reference(&block, &[7, 9], &[7, 9, 0]);

        // Assert
        assert_eq!(in_ram, ("ramcode two: size=2 equal=yes\n".to_string(), 0));
        assert_eq!(whole.1, 0);
        assert_eq!(differs, ("ramcode two: size=2 equal=no\n".to_string(), 1));
    }
}
