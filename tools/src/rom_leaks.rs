//! Nothing we publish may hold ROM data: neither the files of this repository nor build/site.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use regex::bytes::Regex;

use crate::limits::repository_files;
use crate::parallel;

const RUN: usize = 32;

/// Pieces of the ROM that no other file holds by chance.
struct Rom<'a> {
    runs: HashSet<&'a [u8]>,
    hex_list: Regex,
    hex_word: Regex,
}

impl<'a> Rom<'a> {
    fn new(rom: &'a [u8]) -> Result<Rom<'a>> {
        let varied = |run: &&[u8]| run.iter().collect::<HashSet<_>>().len() >= 8;
        Ok(Rom {
            runs: rom
                .as_chunks::<RUN>()
                .0
                .iter()
                .map(<[u8; RUN]>::as_slice)
                .filter(varied)
                .collect(),
            hex_list: Regex::new(r"(?-u)(?:(?:0x|\$)?[0-9A-Fa-f]{2,8}u?[\s,]+){4,}")?,
            hex_word: Regex::new(r"(?-u)(?:0x|\$)?([0-9A-Fa-f]{2,8})u?")?,
        })
    }

    fn holds(&self, data: &[u8]) -> bool {
        data.windows(RUN).any(|window| self.runs.contains(window))
    }

    /// In the bytes themselves, or in a list of hexadecimal numbers.
    fn is_in(&self, data: &[u8]) -> bool {
        self.holds(data)
            || self
                .hex_list
                .find_iter(data)
                .any(|list| self.holds(&self.written_out(list.as_bytes())))
    }

    fn written_out(&self, list: &[u8]) -> Vec<u8> {
        let words = self
            .hex_word
            .captures_iter(list)
            .filter_map(|word| word.get(1));
        let digits = words
            .map(|word| word.as_bytes())
            .filter(|word| word.len() % 2 == 0)
            .flatten();
        let values: Vec<u8> = digits
            .filter_map(|digit| char::from(*digit).to_digit(16))
            .map(|digit| digit as u8)
            .collect();
        values
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| pair[0] << 4 | pair[1])
            .collect()
    }
}

pub fn run() -> Result<()> {
    let image = fs::read("rom/ristar.md")?;
    let rom = Rom::new(&image)?;
    let planted = &image[0x200..0x200 + 3 * RUN];
    let listed: String = planted
        .iter()
        .map(|byte| format!("0x{byte:02X}, "))
        .collect();
    ensure!(
        rom.is_in(planted) && rom.is_in(listed.as_bytes()),
        "FAIL: rom-leaks does not find planted ROM data"
    );
    let home = std::env::var("HOME").context("HOME")?;
    let mut files: Vec<PathBuf> = repository_files()?.into_iter().map(PathBuf::from).collect();
    for entry in fs::read_dir("build/site")? {
        files.push(entry?.path());
    }
    let leaks = parallel::map(&files, parallel::jobs(), |path| -> Result<Vec<String>> {
        let data = fs::read(path)?;
        let holds_home = data
            .windows(home.len())
            .any(|window| window == home.as_bytes());
        let leaks = [
            (rom.is_in(&data), "ROM data"),
            (holds_home, "the path of your home directory"),
        ];
        let leaks = leaks.into_iter().filter(|(leaks, _)| *leaks);
        Ok(leaks
            .map(|(_, what)| format!("{} holds {what}", path.display()))
            .collect())
    });
    let leaks: Vec<String> = leaks.into_iter().collect::<Result<Vec<_>>>()?.concat();
    ensure!(leaks.is_empty(), "{}\nFAIL: rom-leaks", leaks.join("\n"));
    println!("PASS: rom-leaks, {} files", files.len());
    Ok(())
}
