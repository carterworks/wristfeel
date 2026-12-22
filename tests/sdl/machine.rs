//! The console without its game: time passes, and the controller ports can be read as the game reads them.

use ristar_platform::frame_clock::FRAME_MCLK;
use ristar_platform::{abi, devices, window};

use crate::cases::stop;

const LINES_PER_FRAME: i64 = 262;
const PORT_A: u32 = 0xA1_0003;
const PORT_B: u32 = 0xA1_0005;
const DATA_TO_CONTROL: u32 = 6;
const SELECT: u8 = 0x40;
const WIRES: u8 = 0x3F;

/// What a port reads while the game selects one half of the controller's buttons and then the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Port(pub u8, pub u8);

pub const IDLE: Port = Port(0x3F, 0x33);
pub const UP: Port = Port(0x3E, 0x32);
pub const DOWN: Port = Port(0x3D, 0x31);
pub const LEFT: Port = Port(0x3B, 0x33);
pub const RIGHT: Port = Port(0x37, 0x33);
pub const A: Port = Port(0x3F, 0x23);
pub const B: Port = Port(0x2F, 0x33);
pub const C: Port = Port(0x1F, 0x33);
pub const START: Port = Port(0x3F, 0x13);

pub fn open(keeps_keyboard: bool) {
    if !window::open(1, keeps_keyboard) {
        stop("no window opened");
    }
    abi::reset_console();
}

pub fn close() {
    window::close();
}

pub fn poll() -> u32 {
    window::buttons(0)
}

pub fn quit_reason() -> Option<String> {
    window::quit_reason()
}

pub fn frame() -> u32 {
    abi::frames_done()
}

pub fn run_frames(count: u32) {
    let end = frame() + count;
    while frame() < end {
        abi::hold_cpu_until(abi::cpu_time() + FRAME_MCLK / LINES_PER_FRAME);
        abi::catch_up();
    }
}

fn read(data: u32) -> Port {
    let select = |value| {
        devices::write_byte(data, value);
        devices::read_byte(data) & WIRES
    };
    devices::write_byte(data + DATA_TO_CONTROL, SELECT);
    let port = Port(select(SELECT), select(0));
    devices::write_byte(data, SELECT);
    port
}

pub fn port_a() -> Port {
    read(PORT_A)
}

pub fn port_b() -> Port {
    read(PORT_B)
}
