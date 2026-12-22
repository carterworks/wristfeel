//! The types of the names in db/names: a name knows its address and its size.

use core::marker::PhantomData;

use crate::bus;

/// A value of the size that an instruction works on.
pub trait Operand: Copy {
    const BITS: u32;
    fn zero_extended(self) -> u32;
    fn read(address: u32) -> Self;
    fn write(self, address: u32);
}

macro_rules! operand {
    ($type:ty, $read:path, $write:path) => {
        impl Operand for $type {
            const BITS: u32 = <$type>::BITS;

            #[inline]
            fn zero_extended(self) -> u32 {
                self.into()
            }

            #[inline]
            fn read(address: u32) -> Self {
                $read(address)
            }

            #[inline]
            fn write(self, address: u32) {
                $write(address, self);
            }
        }
    };
}

operand!(u8, bus::read_byte, bus::write_byte);
operand!(u16, bus::read_word, bus::write_word);
operand!(u32, bus::read_long, bus::write_long);

/// A variable in RAM.
pub struct Variable<T> {
    pub address: u32,
    size: PhantomData<T>,
}

impl<T: Operand> Variable<T> {
    pub const fn at(address: u32) -> Self {
        Self {
            address,
            size: PhantomData,
        }
    }

    #[inline]
    pub fn read(&self) -> T {
        T::read(self.address)
    }

    #[inline]
    pub fn write(&self, value: T) {
        value.write(self.address);
    }
}

/// A field of the records that begin at a `base`.
pub struct Field<T> {
    pub offset: u32,
    size: PhantomData<T>,
}

impl<T: Operand> Field<T> {
    pub const fn at(offset: u32) -> Self {
        Self {
            offset,
            size: PhantomData,
        }
    }

    /// The field's address, for an instruction of another size.
    #[inline]
    pub fn of(&self, base: u32) -> u32 {
        base.wrapping_add(self.offset)
    }

    #[inline]
    pub fn read(&self, base: u32) -> T {
        T::read(self.of(base))
    }

    #[inline]
    pub fn write(&self, base: u32, value: T) {
        value.write(self.of(base));
    }
}
