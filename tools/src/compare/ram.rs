//! Work RAM, with two running sums that tell whether two copies are equal.

use std::rc::Rc;

use super::random::{Random, mix};

pub const SIZE: usize = 0x1_0000;

/// What a byte at each offset is multiplied by in the sums.
struct Weights([Vec<u64>; 2]);

impl Weights {
    fn new(seed: u64) -> Weights {
        Weights([0xA5A5_A5A5_A5A5_A5A5, 0x5A5A_5A5A_5A5A_5A5A].map(|which| {
            let start = mix(seed ^ which);
            let offsets = 0..SIZE as u64;
            offsets
                .map(|offset| mix(start.wrapping_add(offset)) | 1)
                .collect()
        }))
    }
}

#[derive(Clone)]
pub struct Ram {
    bytes: Vec<u8>,
    pub sums: [u64; 2],
    weights: Rc<Weights>,
}

impl Ram {
    pub fn new(seed: u64) -> Ram {
        Ram {
            bytes: vec![0; SIZE],
            sums: [0; 2],
            weights: Rc::new(Weights::new(seed)),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn copy_from(&mut self, other: &Ram) {
        self.bytes.copy_from_slice(&other.bytes);
        self.sums = other.sums;
    }

    pub fn randomise(&mut self, random: &mut Random) {
        for eight in self.bytes.as_chunks_mut().0 {
            *eight = random.next().to_le_bytes();
        }
        for (sum, weights) in self.sums.iter_mut().zip(&self.weights.0) {
            let products = self.bytes.iter().zip(weights);
            let products = products.map(|(byte, weight)| weight.wrapping_mul(u64::from(*byte)));
            *sum = products.fold(0, u64::wrapping_add);
        }
    }

    pub fn byte(&self, offset: u32) -> u8 {
        self.bytes[offset as usize % SIZE]
    }

    /// Up to four bytes, the highest first.
    pub fn get(&self, offset: u32, size: u8) -> u32 {
        (0..u32::from(size)).fold(0, |value, index| {
            value << 8 | u32::from(self.byte(offset.wrapping_add(index)))
        })
    }

    pub fn put_byte(&mut self, offset: u32, value: u8) {
        let offset = offset as usize % SIZE;
        let change = u64::from(value.wrapping_sub(self.bytes[offset]));
        // The sums wrap at 2^64, but a byte's change at 2^8: they compare writes, not only what is left.
        for (sum, weights) in self.sums.iter_mut().zip(&self.weights.0) {
            *sum = sum.wrapping_add(weights[offset].wrapping_mul(change));
        }
        self.bytes[offset] = value;
    }

    pub fn put(&mut self, offset: u32, value: u32, size: u8) {
        let bytes = value.to_be_bytes();
        let written = &bytes[bytes.len() - usize::from(size)..];
        for (index, byte) in (0..).zip(written) {
            self.put_byte(offset.wrapping_add(index), *byte);
        }
    }
}
