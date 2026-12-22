//! Input movie: lines of a frame and the buttons held from then on, letters of UDLRABCS or "." for none.
//! A line that starts with "#" is a comment.

use std::fs;
use std::io::Result;
use std::path::Path;

pub struct Movie {
    changes: Vec<(u32, u32)>,
}

impl Movie {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let changes = text.lines().filter_map(change).collect();
        Ok(Self { changes })
    }

    pub fn buttons(&self, frame: u32) -> u32 {
        let past = self.changes.iter().take_while(|(from, _)| *from <= frame);
        past.last().map_or(0, |(_, buttons)| *buttons)
    }
}

fn change(line: &str) -> Option<(u32, u32)> {
    if line.starts_with('#') {
        return None;
    }
    let mut words = line.split_whitespace();
    let frame = words.next()?.parse().ok()?;
    let buttons = words
        .next()?
        .chars()
        .fold(0, |held, letter| held | button(letter));
    Some((frame, buttons))
}

const BUTTONS: [(char, u32); 8] = [
    ('U', 0x01),
    ('D', 0x02),
    ('L', 0x04),
    ('R', 0x08),
    ('A', 0x40),
    ('B', 0x10),
    ('C', 0x20),
    ('S', 0x80),
];

fn button(letter: char) -> u32 {
    let known = BUTTONS.iter().find(|(name, _)| *name == letter);
    known.map_or(0, |(_, bit)| *bit)
}

/// How a movie writes the buttons held.
pub fn letters(buttons: u32) -> String {
    if buttons == 0 {
        return ".".into();
    }
    let held = BUTTONS.iter().filter(|(_, bit)| buttons & bit != 0);
    held.map(|(name, _)| *name).collect()
}
