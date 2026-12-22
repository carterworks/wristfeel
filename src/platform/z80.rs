//! The sound processor, as far as Ristar's sound driver uses it: no interrupts and no refresh counter.
//! Its translated driver is C, so the two structures here must match z80.h.

use crate::sound::SoundBoard;

#[repr(C)]
pub struct Z80 {
    registers: [u8; 16],
    ix: u16,
    iy: u16,
    sp: u16,
    pub pc: u16,
    wz: u16,
    /// Clock cycles since the last reset.
    pub cycles: i64,
    pub stop_at: i64,
}

impl Z80 {
    pub const RESET: Self = Self {
        registers: [
            0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        ix: 0xFFFF,
        iy: 0xFFFF,
        sp: 0xFFFF,
        pc: 0,
        wz: 0,
        cycles: 0,
        stop_at: 0,
    };
}

#[repr(C)]
struct DriverImage {
    base: u16,
    size: u16,
    code_end: u16,
    bytes: *const u8,
    mutable_ranges: *const [u16; 2],
    mutable_count: u32,
    run: unsafe extern "C" fn(*mut SoundBoard),
}

unsafe extern "C" {
    static z80_driver_image: DriverImage;
}

/// The sound driver, translated from the ROM.
#[derive(Clone, Copy)]
pub struct Driver;

impl Driver {
    fn image() -> &'static DriverImage {
        // SAFETY: the generated code defines it, and it never changes.
        unsafe { &z80_driver_image }
    }

    pub fn is_loaded_in(self, ram: &[u8]) -> bool {
        let image = Self::image();
        // SAFETY: the generated code gives the size of the array.
        let bytes = unsafe { std::slice::from_raw_parts(image.bytes, image.size.into()) };
        ram[image.base.into()..].starts_with(bytes)
    }

    /// The translation holds only while these bytes stay as they are in the ROM.
    pub fn is_translated_code(self, address: u16) -> bool {
        let image = Self::image();
        let count = image.mutable_count as usize;
        // SAFETY: the generated code gives the size of the array.
        let mutable = unsafe { std::slice::from_raw_parts(image.mutable_ranges, count) };
        (image.base..image.base + image.code_end).contains(&address)
            && !mutable
                .iter()
                .any(|[start, end]| (*start..*end).contains(&address))
    }

    /// Runs the driver until the board's `stop_at`.
    pub fn run(self, board: &mut SoundBoard) {
        // SAFETY: the board starts with the Z80 the driver expects, and the driver passes the same pointer
        // back to the two functions it reaches the board through.
        unsafe { (Self::image().run)(board) }
    }
}
