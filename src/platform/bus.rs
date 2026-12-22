//! The 68000's memory as the game sees it: ROM, RAM, and the devices in between.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::cpu::ADDRESS_BITS;
use crate::devices;
use crate::game::OneThread;

const ROM_SPACE: usize = 0x40_0000;
const RAM_BYTES: usize = 0x1_0000;
const ROM_END: u32 = 0x40_0000;
const DEVICES: u32 = 0xA0_0000;
const RAM_START: u32 = 0xE0_0000;
const NOTHING: u8 = 0xFF;

#[unsafe(export_name = "rom")]
static ROM: OneThread<UnsafeCell<[u8; ROM_SPACE]>> =
    OneThread::new(UnsafeCell::new([0; ROM_SPACE]));
#[unsafe(export_name = "rom_size")]
static ROM_SIZE: AtomicU32 = AtomicU32::new(0);
#[unsafe(export_name = "ram")]
static RAM: OneThread<UnsafeCell<[u8; RAM_BYTES]>> =
    OneThread::new(UnsafeCell::new([0; RAM_BYTES]));

/// Loads the cartridge. What does not fit its address range is left out.
#[cfg(not(target_family = "wasm"))]
pub fn load_rom(image: &[u8]) {
    let size = image.len().min(ROM_SPACE);
    // SAFETY: nothing has read the ROM yet, and the program has one thread.
    unsafe { (&mut *ROM.get())[..size].copy_from_slice(&image[..size]) }
    set_rom_size(size as u32);
}

/// Where the page puts the cartridge before it starts the game.
#[cfg(target_family = "wasm")]
pub fn rom_buffer() -> *mut u8 {
    ROM.get().cast()
}

pub fn set_rom_size(size: u32) {
    ROM_SIZE.store(size.min(ROM_SPACE as u32), Ordering::Relaxed);
}

pub fn rom_image() -> &'static [u8] {
    let size = ROM_SIZE.load(Ordering::Relaxed) as usize;
    // SAFETY: the ROM is loaded once, before anything reads it, and never changes after that.
    unsafe { &(&*ROM.get())[..size] }
}

pub fn with_ram<T>(use_it: impl FnOnce(&[u8; RAM_BYTES]) -> T) -> T {
    // SAFETY: the game runs on one thread, and it does not run while this reads its RAM.
    use_it(unsafe { &*RAM.get() })
}

pub fn clear_ram() {
    // SAFETY: the game runs on one thread, and nothing keeps a reference to the RAM.
    unsafe { RAM.get().write_bytes(0, 1) }
}

#[inline]
fn rom_byte(address: u32) -> u8 {
    rom_image()
        .get(address as usize)
        .copied()
        .unwrap_or(NOTHING)
}

#[inline]
fn ram_byte(address: u32) -> *mut u8 {
    let place = address as usize % RAM_BYTES;
    // SAFETY: the place is inside the RAM.
    unsafe { RAM.get().cast::<u8>().add(place) }
}

#[inline]
fn read_ram(address: u32) -> u8 {
    // SAFETY: the game runs on one thread, and nothing keeps a reference to the RAM.
    unsafe { ram_byte(address).read() }
}

#[inline]
fn write_ram(address: u32, value: u8) {
    // SAFETY: the game runs on one thread, and nothing keeps a reference to the RAM.
    unsafe { ram_byte(address).write(value) }
}

#[inline]
pub fn read_byte(address: u32) -> u8 {
    let address = address & ADDRESS_BITS;
    match address {
        RAM_START.. => read_ram(address),
        ..ROM_END => rom_byte(address),
        ROM_END..DEVICES => NOTHING,
        DEVICES..RAM_START => devices::read_byte(address),
    }
}

#[inline]
pub fn read_word(address: u32) -> u16 {
    let address = address & ADDRESS_BITS;
    match address {
        RAM_START.. => u16::from_be_bytes([read_ram(address), read_ram(address + 1)]),
        ..ROM_END => u16::from_be_bytes([rom_byte(address), rom_byte(address + 1)]),
        ROM_END..DEVICES => 0xFFFF,
        DEVICES..RAM_START => devices::read_word(address),
    }
}

#[inline]
pub fn read_long(address: u32) -> u32 {
    u32::from(read_word(address)) << 16 | u32::from(read_word(address.wrapping_add(2)))
}

#[inline]
pub fn write_byte(address: u32, value: u8) {
    let address = address & ADDRESS_BITS;
    match address {
        RAM_START.. => write_ram(address, value),
        ..DEVICES => {}
        DEVICES..RAM_START => devices::write_byte(address, value),
    }
}

#[inline]
pub fn write_word(address: u32, value: u16) {
    let address = address & ADDRESS_BITS;
    match address {
        RAM_START.. => {
            let [high, low] = value.to_be_bytes();
            write_ram(address, high);
            write_ram(address + 1, low);
        }
        ..DEVICES => {}
        DEVICES..RAM_START => devices::write_word(address, value),
    }
}

#[inline]
pub fn write_long(address: u32, value: u32) {
    write_word(address, (value >> 16) as u16);
    write_word(address.wrapping_add(2), value as u16);
}
