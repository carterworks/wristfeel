//! What the 68000 reaches above its ROM: the sound board, the controllers and the graphics chip.

use crate::abi;

const CPU_CYCLE_MCLK: i64 = 7;
const NOTHING: u8 = 0xFF;

enum Device {
    Sound,
    Controllers,
    SoundBusRequest,
    SoundReset,
    Graphics,
    Psg,
    Nothing,
}

const fn device_at(address: u32) -> Device {
    let place = address & 0xFFFF;
    match (address >> 16 & 0xFF, place) {
        (0xA0, _) => Device::Sound,
        (0xA1, 0..0x20) => Device::Controllers,
        (0xA1, 0x1100..0x1200) => Device::SoundBusRequest,
        (0xA1, 0x1200..0x1300) => Device::SoundReset,
        (0xC0 | 0xC8 | 0xD0 | 0xD8, 0x10..0x18) => Device::Psg,
        (0xC0 | 0xC8 | 0xD0 | 0xD8, 0..0x20) => Device::Graphics,
        _ => Device::Nothing,
    }
}

const fn is_even(address: u32) -> bool {
    address & 1 == 0
}

const fn controller_register(address: u32) -> usize {
    (address >> 1 & 15) as usize
}

fn read_sound(address: u32) -> u8 {
    let mut board = abi::board();
    if !board.is_bus_granted() {
        return NOTHING;
    }
    abi::hold_cpu_until(abi::cpu_time() + CPU_CYCLE_MCLK);
    board.read_from_68000((address & 0x7FFF) as u16, abi::time())
}

fn write_sound(address: u32, value: u8) {
    let mut board = abi::board();
    if board.is_bus_granted() {
        abi::hold_cpu_until(abi::cpu_time() + CPU_CYCLE_MCLK);
        board.write_from_68000((address & 0x7FFF) as u16, value, abi::time());
    }
}

fn read_graphics(address: u32) -> u16 {
    abi::with_vdp(|vdp| match address & 0x1C {
        0x00 => vdp.read_data(),
        0x04 => vdp.read_status(),
        0x08 | 0x0C => vdp.read_counters(),
        _ => 0xFFFF,
    })
}

fn write_graphics(address: u32, value: u16) {
    abi::with_vdp(|vdp| match address & 0x1C {
        0x00 => vdp.write_data(value),
        0x04 => vdp.write_control(value),
        _ => {}
    });
}

pub fn read_word(address: u32) -> u16 {
    match device_at(address) {
        Device::Sound | Device::Controllers => u16::from_be_bytes([read_byte(address); 2]),
        Device::SoundBusRequest if abi::board().is_bus_granted() => 0x0000,
        Device::SoundBusRequest => 0x0100,
        Device::Graphics => read_graphics(address),
        Device::SoundReset | Device::Psg | Device::Nothing => 0xFFFF,
    }
}

pub fn read_byte(address: u32) -> u8 {
    match device_at(address) {
        Device::Sound => read_sound(address),
        Device::Controllers => abi::controllers().read(controller_register(address)),
        Device::SoundBusRequest if !is_even(address) => NOTHING,
        Device::SoundBusRequest
        | Device::SoundReset
        | Device::Graphics
        | Device::Psg
        | Device::Nothing => read_word(address).to_be_bytes()[(address & 1) as usize],
    }
}

pub fn write_word(address: u32, value: u16) {
    let [high, low] = value.to_be_bytes();
    match device_at(address) {
        Device::Sound => write_sound(address, high),
        Device::Controllers => abi::controllers().write(controller_register(address), low),
        Device::SoundBusRequest => abi::board().request_bus(high & 1 != 0, abi::time()),
        Device::SoundReset => abi::board().release_reset(high & 1 != 0, abi::time()),
        Device::Graphics => write_graphics(address, value),
        Device::Psg => abi::board().write_psg(low, abi::time()),
        Device::Nothing => {}
    }
}

pub fn write_byte(address: u32, value: u8) {
    // Each of these listens to one half of the bus only.
    let is_heard = match device_at(address) {
        Device::Controllers | Device::Psg => !is_even(address),
        Device::SoundBusRequest | Device::SoundReset => is_even(address),
        Device::Sound | Device::Graphics | Device::Nothing => true,
    };
    if is_heard {
        write_word(address, u16::from_be_bytes([value; 2]));
    }
}
