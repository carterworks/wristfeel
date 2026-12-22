//! Writes the checksums of every frame, and some of the pictures, into a directory.

use std::fs::{self, File};
use std::io::{BufWriter, Result, Write};
use std::path::{Path, PathBuf};

use crate::hashes;
use crate::vdp_render::{Picture, VISIBLE_LINES};

const TITLE: &str = "# frame fb ram vram cram vsram regs";

pub struct FrameLog {
    hashes: BufWriter<File>,
    pictures: PathBuf,
    /// Every how many frames a picture is written; 0 is never.
    picture_every: u32,
}

impl FrameLog {
    pub fn create(directory: &Path, picture_every: u32) -> Result<Self> {
        let pictures = directory.join("frames");
        fs::create_dir_all(&pictures)?;
        let mut hashes = BufWriter::new(File::create(directory.join("hashes.txt"))?);
        writeln!(hashes, "{TITLE}")?;
        Ok(Self {
            hashes,
            pictures,
            picture_every,
        })
    }

    pub fn record(&mut self, frame: u32, picture: &Picture, ram: &[u8]) {
        let mut written = writeln!(self.hashes, "{}", hashes::line(frame, picture, ram));
        if self.picture_every != 0 && frame.is_multiple_of(self.picture_every) {
            let file = self.pictures.join(format!("{frame:06}.ppm"));
            written = written.and(fs::write(file, portable_pixmap(picture)));
        }
        if let Err(problem) = written {
            eprintln!("ristar: frame {frame} is not in the log: {problem}");
        }
    }

    pub fn finish(mut self) {
        if let Err(problem) = self.hashes.flush() {
            eprintln!("ristar: the frame log is incomplete: {problem}");
        }
    }
}

fn portable_pixmap(picture: &Picture) -> Vec<u8> {
    let width = picture.width();
    let mut file = format!("P6\n{width} {VISIBLE_LINES}\n255\n").into_bytes();
    for line in &picture.pixels()[..VISIBLE_LINES] {
        for pixel in &line[..width as usize] {
            file.extend(&pixel.to_be_bytes()[1..]);
        }
    }
    file
}
