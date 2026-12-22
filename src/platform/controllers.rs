//! The chip that the two controllers are plugged into.

const VERSION: usize = 0;
const DATA: usize = 1;
const CONTROL: usize = 4;
const EXPANSION_PORT: usize = 2;
const SELECT: u8 = 0x40;
const AMERICAN_60_HZ: u8 = 0xA0;

pub struct Controllers {
    registers: [u8; 16],
    /// Up, down, left, right, B, C, A and Start, from the lowest bit.
    pub buttons: [u8; 2],
}

impl Controllers {
    pub const RESET: Self = {
        let mut registers = [0; 16];
        registers[VERSION] = AMERICAN_60_HZ;
        registers[7] = 0xFF;
        registers[10] = 0xFF;
        registers[13] = 0xFB;
        Self {
            registers,
            buttons: [0; 2],
        }
    };

    /// A controller has more buttons than wires, so the game selects which half it sends.
    fn wires(&self, port: usize) -> u8 {
        let Some(buttons) = self.buttons.get(port) else {
            return 0x7F;
        };
        let is_first_half = self.registers[CONTROL + port] & SELECT == 0
            || self.registers[DATA + port] & SELECT != 0;
        if is_first_half {
            0x7F & !(buttons & 0x3F)
        } else {
            0x33 & !(buttons >> 2 & 0x30 | buttons & 0x03)
        }
    }

    pub fn read(&self, register: usize) -> u8 {
        let value = self.registers[register];
        if !(DATA..=DATA + EXPANSION_PORT).contains(&register) {
            return value;
        }
        let port = register - DATA;
        let written = 0x80 | self.registers[CONTROL + port];
        value & written | self.wires(port) & !written
    }

    pub fn write(&mut self, register: usize, value: u8) {
        match register {
            VERSION | 8 | 11 | 14 => {}
            9 | 12 | 15 => self.registers[register] = value & 0xF8,
            _ => self.registers[register] = value,
        }
    }
}
