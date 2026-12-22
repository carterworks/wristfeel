use std::fmt;

use crate::text::Error;

pub const ADDRESS_SPACE: u32 = 0x100_0000;

pub const ADDRESS_MASK: u32 = ADDRESS_SPACE - 1;

pub fn mask(addr: i64) -> u32 {
    (addr & i64::from(ADDRESS_MASK)) as u32
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub base: u32,
    pub data: Vec<u8>,
    pub name: String,
}

impl Segment {
    pub fn new(base: i64, data: &[u8], name: &str) -> Segment {
        Segment {
            base: mask(base),
            data: data.to_vec(),
            name: name.to_string(),
        }
    }

    pub fn end(&self) -> i64 {
        i64::from(self.base) + self.data.len() as i64
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub flat: Vec<u8>,
    pub segments: Vec<Segment>,
}

impl fmt::Debug for Image {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Printing the 16 MiB buffer would drown every assertion message.
        formatter
            .debug_struct("Image")
            .field("segments", &self.segments)
            .finish_non_exhaustive()
    }
}

impl Default for Image {
    fn default() -> Self {
        Image::new()
    }
}

impl Image {
    pub fn new() -> Image {
        Image {
            flat: vec![0; ADDRESS_SPACE as usize],
            segments: Vec::new(),
        }
    }

    pub fn from_rom(data: &[u8]) -> Result<Image, Error> {
        let mut image = Image::new();
        image.add_segment(0, data, "rom")?;
        Ok(image)
    }

    pub fn add_segment(&mut self, base: i64, data: &[u8], name: &str) -> Result<&Segment, Error> {
        let base = mask(base);
        let start = i64::from(base);
        let end = start + data.len() as i64;
        if end > i64::from(ADDRESS_SPACE) {
            return Err(Error::new(format!(
                "segment {} at 0x{:06X} does not fit in the 24-bit address space",
                name, base
            )));
        }
        if let Some(segment) = self
            .segments
            .iter()
            .find(|segment| start < segment.end() && i64::from(segment.base) < end)
        {
            return Err(Error::new(format!(
                "segment {} at 0x{:06X} overlaps segment {} at 0x{:06X}",
                name, base, segment.name, segment.base
            )));
        }
        self.flat[base as usize..base as usize + data.len()].copy_from_slice(data);
        self.segments.push(Segment::new(start, data, name));
        Ok(self
            .segments
            .last()
            .expect("a segment was pushed just above"))
    }

    pub fn segment_index_of(&self, addr: i64) -> Option<usize> {
        let addr = i64::from(mask(addr));
        self.segments
            .iter()
            .position(|segment| i64::from(segment.base) <= addr && addr < segment.end())
    }

    pub fn segment_of(&self, addr: i64) -> Option<&Segment> {
        self.segment_index_of(addr)
            .map(|index| &self.segments[index])
    }

    pub fn contains(&self, addr: i64) -> bool {
        self.segment_index_of(addr).is_some()
    }

    pub fn contains_range(&self, addr: i64, length: i64) -> bool {
        let addr = mask(addr);
        self.segment_of(i64::from(addr))
            .is_some_and(|segment| i64::from(addr) + length <= segment.end())
    }

    pub fn read(&self, addr: i64, size: usize) -> Option<u64> {
        debug_assert!(size <= 8, "read of {size} bytes does not fit in a u64");
        let addr = mask(addr) as usize;
        if !self.contains_range(addr as i64, size as i64) {
            return None;
        }
        Some(
            self.flat[addr..addr + size]
                .iter()
                .fold(0u64, |value, &byte| (value << 8) | u64::from(byte)),
        )
    }

    pub fn read_long(&self, addr: i64) -> Option<u32> {
        self.read(addr, 4).map(|value| value as u32)
    }
}
