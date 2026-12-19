//! The 24-bit address space the static analysis works on (`tools/m68k/image.py`).
//!
//! The 68000 masks every address to 24 bits, so `jmp $9000.w` (which the decoder reports as
//! `0xFFFF9000`) and `jmp $FF9000.l` are the same place. An [`Image`] keeps one flat 16 MiB
//! buffer so [`decode`](crate::decode()) can be pointed at any segment, plus the segment list
//! needed to tell code from holes.

use std::fmt;

use thiserror::Error;

use crate::python::repr_str;

/// Size of the 68000 address space in bytes (`ADDRESS_SPACE`, 16 MiB).
pub const ADDRESS_SPACE: u32 = 0x100_0000;

/// Mask that keeps the 24 address bits the 68000 drives (`ADDRESS_MASK`).
pub const ADDRESS_MASK: u32 = ADDRESS_SPACE - 1;

/// Masks `addr` to 24 bits, like Python's `addr & ADDRESS_MASK`.
///
/// Negative values wrap the way Python's infinite two's complement does, so `mask(-1)` is
/// `0xFFFFFF`.
///
/// ```
/// assert_eq!(m68k_core::mask(0xFFFF_9000), 0xFF_9000);
/// assert_eq!(m68k_core::mask(-1), 0xFF_FFFF);
/// ```
pub fn mask(addr: i64) -> u32 {
    (addr & i64::from(ADDRESS_MASK)) as u32
}

/// One loaded region of the address space: the ROM or a block of code copied to RAM.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    /// First address, already masked to 24 bits.
    pub base: u32,
    /// The bytes of the region.
    pub data: Vec<u8>,
    /// The name given when the segment was added (shown in error messages and reports).
    pub name: String,
}

impl Segment {
    /// Creates a segment at `base` (masked to 24 bits) holding a copy of `data`.
    pub fn new(base: i64, data: &[u8], name: &str) -> Segment {
        Segment {
            base: mask(base),
            data: data.to_vec(),
            name: name.to_string(),
        }
    }

    /// Returns the address one past the last byte. It may equal [`ADDRESS_SPACE`].
    pub fn end(&self) -> i64 {
        i64::from(self.base) + self.data.len() as i64
    }

    /// Returns the number of bytes in the segment.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Returns true when the segment holds no bytes; such a segment never contains an address.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Returns the Python `repr`, for example `Segment(0xFF9000, 2218, 'ram_code')`.
    pub fn repr(&self) -> String {
        format!(
            "Segment(0x{:06X}, {}, {})",
            self.base,
            self.data.len(),
            repr_str(&self.name)
        )
    }
}

/// Why [`Image::add_segment`] refused a segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageErrorCause {
    /// The segment would run past the end of the 24-bit address space.
    DoesNotFit,
    /// The segment shares at least one byte with a segment added earlier.
    Overlaps,
}

/// The `ValueError` that Python's `Image.add_segment` raises, with the same message.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct ImageError {
    /// Which check failed.
    pub cause: ImageErrorCause,
    /// The exact text of the Python exception.
    pub message: String,
}

impl ImageError {
    /// Returns the name of the Python exception class, always `"ValueError"`.
    pub fn kind(&self) -> &'static str {
        "ValueError"
    }
}

/// The whole 24-bit address space: a flat 16 MiB buffer plus the segments loaded into it.
///
/// Bytes outside every segment read as zero through [`Image::flat`], exactly as Python's
/// `bytearray` does, which is what [`decode`](crate::decode()) sees past a segment's end.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    /// The 16 MiB address space; every segment's bytes are copied here at its base.
    pub flat: Vec<u8>,
    /// The segments in the order they were added.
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
    /// Creates an empty address space: 16 MiB of zeros and no segments.
    pub fn new() -> Image {
        Image {
            flat: vec![0; ADDRESS_SPACE as usize],
            segments: Vec::new(),
        }
    }

    /// Creates an image holding `data` as the segment `"rom"` at address 0.
    ///
    /// Python's `Image.from_rom` takes a path; this takes the bytes so the library never
    /// touches the file system.
    ///
    /// # Errors
    ///
    /// [`ImageErrorCause::DoesNotFit`] when `data` is larger than 16 MiB.
    pub fn from_rom(data: &[u8]) -> Result<Image, ImageError> {
        let mut image = Image::new();
        image.add_segment(0, data, "rom")?;
        Ok(image)
    }

    /// Copies `data` into the address space at `base` (masked to 24 bits) and records it as a
    /// segment named `name`.
    ///
    /// Returns the new segment.
    ///
    /// # Errors
    ///
    /// Leaves the image unchanged and returns [`ImageErrorCause::DoesNotFit`] when the segment
    /// would run past 16 MiB, or [`ImageErrorCause::Overlaps`] when it shares a byte with an
    /// earlier segment. The message is Python's.
    ///
    /// ```
    /// use m68k_core::{Image, ImageErrorCause};
    ///
    /// let mut image = Image::new();
    /// image.add_segment(0x1FF_9000, &[0x4E, 0x75], "ram_code")?;
    /// let found = image.segment_of(0xFFFF_9000).map(|segment| segment.name.as_str());
    /// assert_eq!(found, Some("ram_code"));
    /// let error = image.add_segment(0xFF_9001, &[0], "late").unwrap_err();
    /// assert_eq!(error.cause, ImageErrorCause::Overlaps);
    /// assert_eq!(
    ///     error.message,
    ///     "segment 'late' at 0xFF9001 overlaps segment 'ram_code' at 0xFF9000"
    /// );
    /// # Ok::<(), m68k_core::ImageError>(())
    /// ```
    pub fn add_segment(
        &mut self,
        base: i64,
        data: &[u8],
        name: &str,
    ) -> Result<&Segment, ImageError> {
        let base = mask(base);
        let start = i64::from(base);
        let end = start + data.len() as i64;
        if end > i64::from(ADDRESS_SPACE) {
            return Err(ImageError {
                cause: ImageErrorCause::DoesNotFit,
                message: format!(
                    "segment {} at 0x{:06X} does not fit in the 24-bit address space",
                    repr_str(name),
                    base
                ),
            });
        }
        if let Some(segment) = self
            .segments
            .iter()
            .find(|segment| start < segment.end() && i64::from(segment.base) < end)
        {
            return Err(ImageError {
                cause: ImageErrorCause::Overlaps,
                message: format!(
                    "segment {} at 0x{:06X} overlaps segment {} at 0x{:06X}",
                    repr_str(name),
                    base,
                    repr_str(&segment.name),
                    segment.base
                ),
            });
        }
        self.flat[base as usize..base as usize + data.len()].copy_from_slice(data);
        self.segments.push(Segment::new(start, data, name));
        Ok(self
            .segments
            .last()
            .expect("a segment was pushed just above"))
    }

    /// Returns the index in [`Image::segments`] of the segment holding `addr` (masked to 24
    /// bits), or `None` when `addr` falls in a hole.
    ///
    /// Two addresses are in the same segment exactly when their indices are equal, which is
    /// what Python tests with `is`.
    pub fn segment_index_of(&self, addr: i64) -> Option<usize> {
        let addr = i64::from(mask(addr));
        self.segments
            .iter()
            .position(|segment| i64::from(segment.base) <= addr && addr < segment.end())
    }

    /// Returns the segment holding `addr` (masked to 24 bits), or `None` for a hole.
    pub fn segment_of(&self, addr: i64) -> Option<&Segment> {
        self.segment_index_of(addr)
            .map(|index| &self.segments[index])
    }

    /// Returns true when `addr` (masked to 24 bits) lies in a segment.
    pub fn contains(&self, addr: i64) -> bool {
        self.segment_index_of(addr).is_some()
    }

    /// Returns true when `addr` (masked) lies in a segment and `addr + length` does not run past
    /// that segment's end.
    ///
    /// Like Python, only `addr` is masked: a range crossing 16 MiB is never contained.
    pub fn contains_range(&self, addr: i64, length: i64) -> bool {
        let addr = mask(addr);
        self.segment_of(i64::from(addr))
            .is_some_and(|segment| i64::from(addr) + length <= segment.end())
    }

    /// Reads `size` bytes big-endian at `addr` (masked), or returns `None` when they are not
    /// all inside one segment.
    ///
    /// # Panics
    ///
    /// In debug builds, when `size` is above 8: the value would not fit in a `u64`. Every
    /// caller reads 1, 2 or 4 bytes.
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

    /// Reads a big-endian long at `addr` (masked), or `None` when it is not inside one segment.
    pub fn read_long(&self, addr: i64) -> Option<u32> {
        self.read(addr, 4).map(|value| value as u32)
    }

    /// Reads a big-endian word at `addr` (masked), or `None` when it is not inside one segment.
    pub fn read_word(&self, addr: i64) -> Option<u16> {
        self.read(addr, 2).map(|value| value as u16)
    }

    /// Returns the length of the first segment based at address 0, or 0 when there is none.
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

    fn rom_and_ram() -> Image {
        let mut image = Image::new();
        image.add_segment(0, &[1, 2, 3, 4], "rom").unwrap();
        image
            .add_segment(0x1FF_9000, &[0x4E, 0x75], "ram_code")
            .unwrap();
        image
    }

    #[test]
    fn mask_wraps_negative_and_wide_addresses() {
        assert_eq!(mask(-1), 0xFF_FFFF);
        assert_eq!(mask(0xFFFF_9000), 0xFF_9000);
        assert_eq!(mask(0x1FF_9000), 0xFF_9000);
        assert_eq!(ADDRESS_MASK, 0xFF_FFFF);
    }

    #[test]
    fn segment_reports_its_extent() {
        let segment = Segment::new(0x1FF_9000, &[0; 3], "ram");

        assert_eq!(segment.base, 0xFF_9000);
        assert_eq!(segment.end(), 0xFF_9003);
        assert_eq!(segment.len(), 3);
        assert!(!segment.is_empty());
        assert!(Segment::default().is_empty());
    }

    #[test]
    fn segment_repr_matches_python() {
        let segment = Segment::new(0xFF_9000, &[0; 3], "ram");

        assert_eq!(segment.repr(), "Segment(0xFF9000, 3, 'ram')");
    }

    #[test]
    fn new_and_default_are_empty_16_mib() {
        let image = Image::default();

        assert_eq!(image.flat.len(), ADDRESS_SPACE as usize);
        assert!(image.segments.is_empty());
        assert_eq!(image, Image::new());
        assert_eq!(format!("{image:?}"), "Image { segments: [], .. }");
    }

    #[test]
    fn from_rom_maps_the_rom_at_zero() {
        let image = Image::from_rom(&[0xAB, 0xCD]).unwrap();

        assert_eq!(image.segments[0].name, "rom");
        assert_eq!(image.read_word(0), Some(0xABCD));
        assert_eq!(image.rom_size(), 2);
        assert!(Image::from_rom(&vec![0; ADDRESS_SPACE as usize + 1]).is_err());
    }

    #[test]
    fn segments_are_found_through_the_mask() {
        let image = rom_and_ram();

        assert_eq!(image.segment_of(0xFFFF_9000).unwrap().name, "ram_code");
        assert_eq!(image.segment_index_of(0xFF_9001), Some(1));
        assert_eq!(image.segment_index_of(0xFF_9002), None);
        assert!(image.segment_of(4).is_none());
    }

    #[test]
    fn contains_checks_single_addresses_and_ranges() {
        let image = rom_and_ram();

        assert!(image.contains(3));
        assert!(!image.contains(4));
        assert!(image.contains_range(2, 2));
        assert!(!image.contains_range(2, 3));
        assert!(image.contains_range(0xFFFF_9000, 2));
        assert!(image.contains_range(3, -1));
    }

    #[test]
    fn reads_are_big_endian_and_bounded_by_the_segment() {
        let image = rom_and_ram();

        assert_eq!(image.read(1, 1), Some(2));
        assert_eq!(image.read(0, 3), Some(0x01_0203));
        assert_eq!(image.read_long(0), Some(0x0102_0304));
        assert_eq!(image.read_long(1), None);
        assert_eq!(image.read_word(3), None);
        assert_eq!(image.read_word(0xFF_9000), Some(0x4E75));
    }

    #[test]
    fn rom_size_is_zero_without_a_segment_at_zero() {
        let mut image = Image::new();
        image.add_segment(0x100, &[0; 8], "late").unwrap();

        assert_eq!(image.rom_size(), 0);
    }

    #[test]
    fn overlapping_and_oversized_segments_fail_like_python() {
        let mut image = Image::new();
        image.add_segment(0, &[0; 4], "r").unwrap();

        let overlap = image.add_segment(2, &[0; 2], "it's").unwrap_err();
        let oversized = image.add_segment(0xFF_FFFF, &[0; 2], "tail").unwrap_err();

        assert_eq!(overlap.cause, ImageErrorCause::Overlaps);
        assert_eq!(
            overlap.to_string(),
            "segment \"it's\" at 0x000002 overlaps segment 'r' at 0x000000"
        );
        assert_eq!(oversized.cause, ImageErrorCause::DoesNotFit);
        assert_eq!(
            oversized.message,
            "segment 'tail' at 0xFFFFFF does not fit in the 24-bit address space"
        );
        assert_eq!(oversized.kind(), "ValueError");
        assert_eq!(image.segments.len(), 1);
    }

    #[test]
    fn a_segment_may_end_exactly_at_16_mib() {
        let mut image = Image::new();

        let segment = image.add_segment(0xFF_FFFE, &[0x12, 0x34], "tail").unwrap();

        assert_eq!(segment.end(), i64::from(ADDRESS_SPACE));
        assert_eq!(image.read_word(-2), Some(0x1234));
    }
}
