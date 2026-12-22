//! The code the game decompresses into work RAM and runs there.

use crate::text::{Error, content_lines, parse_decimal, parse_hex};

pub struct Block {
    pub name: String,
    pub destination: i64,
    source: usize,
    size: usize,
}

impl Block {
    pub fn decompress(&self, rom: &[u8]) -> Result<Vec<u8>, Error> {
        let data = decompress(rom, self.source)?;
        if data.len() != self.size {
            return Err(Error::new(format!(
                "ramcode.txt: {} is {} bytes long, not {}",
                self.name,
                data.len(),
                self.size
            )));
        }
        Ok(data)
    }
}

pub fn read_blocks(text: &str) -> Result<Vec<Block>, Error> {
    content_lines(text)
        .map(|(number, line)| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [source, destination, size, name] = fields[..] else {
                return Err(Error::new(format!(
                    "ramcode.txt:{number}: expected SOURCE DESTINATION SIZE NAME"
                )));
            };
            Ok(Block {
                name: name.to_string(),
                destination: parse_hex(destination)?,
                source: parse_hex(source)? as usize,
                size: parse_decimal(size)? as usize,
            })
        })
        .collect()
}

struct BitReader<'a> {
    rom: &'a [u8],
    position: usize,
    byte_value: u8,
    bits_left: u32,
}

impl BitReader<'_> {
    fn new(rom: &[u8], position: usize) -> BitReader<'_> {
        BitReader {
            rom,
            position,
            byte_value: 0,
            bits_left: 0,
        }
    }

    fn next_byte(&mut self) -> Result<u8, Error> {
        let byte = self
            .rom
            .get(self.position)
            .copied()
            .ok_or_else(|| Error::new("a compressed stream runs past the end of the ROM"))?;
        self.position += 1;
        Ok(byte)
    }

    fn bit(&mut self) -> Result<u8, Error> {
        if self.bits_left == 0 {
            self.byte_value = self.next_byte()?;
            self.bits_left = 8;
        }
        self.bits_left -= 1;
        Ok((self.byte_value >> self.bits_left) & 1)
    }
}

fn decompress(rom: &[u8], source: usize) -> Result<Vec<u8>, Error> {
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
                return Ok(out);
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
            return Err(Error::new(format!(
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
