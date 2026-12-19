use std::fmt;

use crate::python::repr_str;

pub const ADDRESS_SPACE: u32 = 0x100_0000;
pub const ADDRESS_MASK: u32 = ADDRESS_SPACE - 1;

pub fn mask(addr: i64) -> u32 {
    (addr & ADDRESS_MASK as i64) as u32
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
        self.base as i64 + self.data.len() as i64
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn repr(&self) -> String {
        format!(
            "Segment(0x{:06X}, {}, {})",
            self.base,
            self.data.len(),
            repr_str(&self.name)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageError {
    pub message: String,
}

impl ImageError {
    pub fn kind(&self) -> &'static str {
        "ValueError"
    }
}

impl fmt::Display for ImageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ImageError {}

pub struct Image {
    pub flat: Vec<u8>,
    pub segments: Vec<Segment>,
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

    pub fn from_rom(data: &[u8]) -> Result<Image, ImageError> {
        let mut image = Image::new();
        image.add_segment(0, data, "rom")?;
        Ok(image)
    }

    pub fn add_segment(
        &mut self,
        base: i64,
        data: &[u8],
        name: &str,
    ) -> Result<&Segment, ImageError> {
        let base = mask(base);
        let start = base as i64;
        let end = start + data.len() as i64;
        if end > ADDRESS_SPACE as i64 {
            return Err(ImageError {
                message: format!(
                    "segment {} at 0x{:06X} does not fit in the 24-bit address space",
                    repr_str(name),
                    base
                ),
            });
        }
        for segment in &self.segments {
            if start < segment.end() && (segment.base as i64) < end {
                return Err(ImageError {
                    message: format!(
                        "segment {} at 0x{:06X} overlaps segment {} at 0x{:06X}",
                        repr_str(name),
                        base,
                        repr_str(&segment.name),
                        segment.base
                    ),
                });
            }
        }
        self.flat[base as usize..base as usize + data.len()].copy_from_slice(data);
        self.segments.push(Segment::new(base as i64, data, name));
        Ok(self.segments.last().expect("segment was just pushed"))
    }

    pub fn segment_index_of(&self, addr: i64) -> Option<usize> {
        let addr = mask(addr) as i64;
        self.segments
            .iter()
            .position(|segment| segment.base as i64 <= addr && addr < segment.end())
    }

    pub fn segment_of(&self, addr: i64) -> Option<&Segment> {
        self.segment_index_of(addr)
            .map(|index| &self.segments[index])
    }

    pub fn contains(&self, addr: i64) -> bool {
        self.segment_of(addr).is_some()
    }

    pub fn contains_range(&self, addr: i64, length: i64) -> bool {
        let addr = mask(addr);
        match self.segment_of(addr as i64) {
            Some(segment) => addr as i64 + length <= segment.end(),
            None => false,
        }
    }

    pub fn read(&self, addr: i64, size: usize) -> Option<u64> {
        debug_assert!(size <= 8);
        let addr = mask(addr) as usize;
        if !self.contains_range(addr as i64, size as i64) {
            return None;
        }
        Some(
            self.flat[addr..addr + size]
                .iter()
                .fold(0u64, |value, &byte| (value << 8) | byte as u64),
        )
    }

    pub fn read_long(&self, addr: i64) -> Option<u32> {
        self.read(addr, 4).map(|value| value as u32)
    }

    pub fn read_word(&self, addr: i64) -> Option<u16> {
        self.read(addr, 2).map(|value| value as u16)
    }

    pub fn rom_size(&self) -> usize {
        self.segments
            .iter()
            .find(|segment| segment.base == 0)
            .map_or(0, Segment::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_wraps_negative_and_wide_addresses() {
        assert_eq!(mask(-1), 0xFF_FFFF);
        assert_eq!(mask(0xFFFF_9000), 0xFF_9000);
        assert_eq!(mask(0x1FF_9000), 0xFF_9000);
    }

    #[test]
    fn segments_are_found_through_the_mask() {
        let mut image = Image::new();
        image.add_segment(0, &[1, 2, 3, 4], "rom").unwrap();
        image
            .add_segment(0x1FF_9000, &[0x4E, 0x75], "ram_code")
            .unwrap();
        assert_eq!(image.segment_of(0xFFFF_9000).unwrap().name, "ram_code");
        assert_eq!(image.segment_index_of(0xFF_9001), Some(1));
        assert_eq!(image.read_long(0), Some(0x0102_0304));
        assert_eq!(image.read_word(3), None);
        assert_eq!(image.read_word(0xFF_9000), Some(0x4E75));
        assert!(!image.contains(4));
        assert!(image.contains_range(2, 2));
        assert!(!image.contains_range(2, 3));
        assert_eq!(image.rom_size(), 4);
    }

    #[test]
    fn overlapping_and_oversized_segments_fail_like_python() {
        let mut image = Image::new();
        image.add_segment(0, &[0; 4], "r").unwrap();
        let overlap = image.add_segment(2, &[0; 2], "it's").unwrap_err();
        assert_eq!(
            overlap.message,
            "segment \"it's\" at 0x000002 overlaps segment 'r' at 0x000000"
        );
        let oversized = image.add_segment(0xFF_FFFF, &[0; 2], "tail").unwrap_err();
        assert_eq!(
            oversized.message,
            "segment 'tail' at 0xFFFFFF does not fit in the 24-bit address space"
        );
        assert_eq!(oversized.kind(), "ValueError");
        assert_eq!(image.segments.len(), 1);
    }

    #[test]
    fn segment_repr_matches_python() {
        let segment = Segment::new(0xFF_9000, &[0; 3], "ram");
        assert_eq!(segment.repr(), "Segment(0xFF9000, 3, 'ram')");
    }
}
