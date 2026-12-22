//! Writes the game's sound as a 48 kHz stereo WAV file.

use std::fs::File;
use std::io::{BufWriter, Error, Result, Seek, SeekFrom, Write};
use std::path::Path;

use crate::mixer::OUTPUT_RATE;

const BYTES_PER_FRAME: u32 = 4;
const HEADER_BYTES: u32 = 44;

pub struct WavWriter {
    file: BufWriter<File>,
    data_bytes: u32,
}

impl WavWriter {
    pub fn create(path: &Path) -> Result<Self> {
        let mut writer = Self {
            file: BufWriter::new(File::create(path)?),
            data_bytes: 0,
        };
        writer.write_header()?;
        Ok(writer)
    }

    fn write_header(&mut self) -> Result<()> {
        let rate = OUTPUT_RATE as u32;
        let mut header = Vec::with_capacity(HEADER_BYTES as usize);
        header.extend(b"RIFF");
        header.extend((HEADER_BYTES - 8 + self.data_bytes).to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16u32.to_le_bytes());
        header.extend(1u16.to_le_bytes());
        header.extend(2u16.to_le_bytes());
        header.extend(rate.to_le_bytes());
        header.extend((rate * BYTES_PER_FRAME).to_le_bytes());
        header.extend((BYTES_PER_FRAME as u16).to_le_bytes());
        header.extend(16u16.to_le_bytes());
        header.extend(b"data");
        header.extend(self.data_bytes.to_le_bytes());
        self.file.write_all(&header)
    }

    pub fn write(&mut self, samples: &[[i16; 2]]) -> Result<()> {
        let bytes: Vec<u8> = samples
            .as_flattened()
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        let end = u64::from(HEADER_BYTES + self.data_bytes) + bytes.len() as u64;
        if u32::try_from(end).is_err() {
            return Err(Error::other("a WAV file cannot be larger than 4 GB"));
        }
        self.data_bytes += bytes.len() as u32;
        self.file.write_all(&bytes)
    }

    /// The header says how long the sound is, so it is written again at the end.
    pub fn finish(mut self) -> Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.write_header()?;
        self.file.flush()
    }
}
