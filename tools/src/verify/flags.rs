//! The condition codes N, Z, V and C.

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    pub n: bool,
    pub z: bool,
    pub v: bool,
    pub c: bool,
}

impl Flags {
    pub fn all() -> impl Iterator<Item = Flags> {
        (0..16).map(Flags::from_bits)
    }

    fn from_bits(bits: u8) -> Flags {
        let [n, z, v, c] = [8, 4, 2, 1].map(|bit| bits & bit != 0);
        Flags { n, z, v, c }
    }

    pub fn of_result(value: u32, bits: u32) -> Flags {
        Flags {
            n: value >> (bits - 1) & 1 != 0,
            z: value & mask(bits) == 0,
            v: false,
            c: false,
        }
    }

    pub fn of_sum(source: u32, destination: u32, bits: u32) -> Flags {
        let (source, destination) = (source & mask(bits), destination & mask(bits));
        let result = source.wrapping_add(destination) & mask(bits);
        Flags {
            v: (source ^ result) & (destination ^ result) & sign(bits) != 0,
            c: result < source,
            ..Flags::of_result(result, bits)
        }
    }

    pub fn of_difference(source: u32, destination: u32, bits: u32) -> Flags {
        let (source, destination) = (source & mask(bits), destination & mask(bits));
        let result = destination.wrapping_sub(source) & mask(bits);
        Flags {
            v: (source ^ destination) & (result ^ destination) & sign(bits) != 0,
            c: destination < source,
            ..Flags::of_result(result, bits)
        }
    }

    /// Whether a branch on the 68000's condition number `condition` is taken.
    pub fn meet(self, condition: u8) -> bool {
        let Flags { n, z, v, c } = self;
        let even = match condition >> 1 {
            0 => true,
            1 => !c && !z,
            2 => !c,
            3 => !z,
            4 => !v,
            5 => !n,
            6 => n == v,
            _ => !z && n == v,
        };
        even != (condition & 1 == 1)
    }
}

pub fn mask(bits: u32) -> u32 {
    u32::MAX >> (32 - bits)
}

fn sign(bits: u32) -> u32 {
    1 << (bits - 1)
}
