//! The 68000's registers and flags, and the steps that hand-written functions are made of.

use core::cell::Cell;

use crate::bus;
use crate::places::Operand;

pub(crate) const REFRESH_PERIOD_MCLK: i64 = 128 * 7;
pub(crate) const ADDRESS_BITS: u32 = 0xFF_FFFF;

#[repr(transparent)]
pub struct Register(Cell<u32>);

impl Register {
    const fn zero() -> Self {
        Self(Cell::new(0))
    }

    #[inline]
    pub fn long(&self) -> u32 {
        self.0.get()
    }

    #[inline]
    pub fn word(&self) -> u16 {
        self.long() as u16
    }

    #[inline]
    pub fn byte(&self) -> u8 {
        self.long() as u8
    }

    #[inline]
    pub fn set_long(&self, value: u32) {
        self.0.set(value);
    }

    /// Keeps the high word.
    #[inline]
    pub fn set_word(&self, value: u16) {
        self.set_long(self.long() & 0xFFFF_0000 | u32::from(value));
    }

    /// Keeps the other three bytes.
    #[inline]
    pub fn set_byte(&self, value: u8) {
        self.set_long(self.long() & 0xFFFF_FF00 | u32::from(value));
    }

    #[inline]
    pub fn advance(&self, bytes: u32) {
        self.set_long(self.long().wrapping_add(bytes));
    }
}

/// Hand-written functions compare values, not flags, so they can set one but not read it.
#[repr(transparent)]
pub struct Flag(Cell<u8>);

impl Flag {
    const fn clear() -> Self {
        Self(Cell::new(0))
    }

    #[inline]
    pub fn set(&self, is_set: bool) {
        self.0.set(is_set.into());
    }

    #[inline]
    pub(crate) fn bit(&self) -> u8 {
        self.0.get()
    }

    /// `value` shifted left by one, with this flag as its new lowest bit.
    #[inline]
    pub fn shifted_into(&self, value: u32) -> u32 {
        value << 1 | u32::from(self.bit())
    }
}

/// Must match `struct cpu` in m68k.h. The game changes it behind Rust's back, hence the cells.
#[repr(C)]
pub struct Cpu {
    pub d: [Register; 8],
    pub a: [Register; 8],
    pub(crate) pc: Cell<u32>,
    user_stack: Cell<u32>,
    pub x: Flag,
    pub n: Flag,
    pub z: Flag,
    pub v: Flag,
    pub c: Flag,
    pub(crate) interrupt_mask: Cell<u8>,
    pub(crate) is_supervisor: Cell<u8>,
    pub(crate) irq: Cell<u8>,
    /// Master clocks since the start of the frame.
    pub(crate) cycles: Cell<i64>,
    pub(crate) cycle_end: Cell<i64>,
    pub(crate) pending: Cell<i64>,
    pub(crate) refresh_deadline: Cell<i64>,
    pub(crate) instruction: Cell<u32>,
    pub(crate) jump_from: Cell<u32>,
    pub(crate) jump_kind: Cell<u8>,
}

/// How a function ends. Only [`Cpu::rts`] and [`Cpu::jump`] make one, so none can forget to.
#[must_use]
pub struct Exit {
    is_jump: bool,
}

/// An interrupt handler dropped the return address, so every function up to the handler's caller returns at once.
#[must_use]
pub struct ReturnAddressDropped(());

/// What a function leaves to its caller. It never jumps itself: Rust cannot promise that a jump leaves the stack as it
/// is, so the C that the translator writes around it jumps after it has returned.
pub type Next = Result<Exit, ReturnAddressDropped>;

/// Whether the caller is to jump to `pc`.
#[inline]
pub fn is_jump(next: Next) -> bool {
    next.is_ok_and(|exit| exit.is_jump)
}

impl Cpu {
    pub const fn powered_off() -> Self {
        Self {
            d: [const { Register::zero() }; 8],
            a: [const { Register::zero() }; 8],
            pc: Cell::new(0),
            user_stack: Cell::new(0),
            x: Flag::clear(),
            n: Flag::clear(),
            z: Flag::clear(),
            v: Flag::clear(),
            c: Flag::clear(),
            interrupt_mask: Cell::new(0),
            is_supervisor: Cell::new(0),
            irq: Cell::new(0),
            cycles: Cell::new(0),
            cycle_end: Cell::new(0),
            pending: Cell::new(0),
            refresh_deadline: Cell::new(0),
            instruction: Cell::new(0),
            jump_from: Cell::new(0),
            jump_kind: Cell::new(0),
        }
    }

    pub fn status(&self) -> u16 {
        let flags = [&self.x, &self.n, &self.z, &self.v, &self.c];
        let flags = flags
            .into_iter()
            .fold(0, |bits, flag| bits << 1 | u16::from(flag.bit()));
        u16::from(self.is_supervisor.get()) << 13
            | u16::from(self.interrupt_mask.get()) << 8
            | flags
    }

    #[inline]
    pub(crate) fn settle_pending(&self) {
        self.cycles.set(self.cycles.get() + self.pending.take());
    }

    /// Where the original's instruction at `pc` starts: an interrupt may run here.
    #[inline]
    pub fn sync(&self, pc: u32) -> Result<(), ReturnAddressDropped> {
        self.settle_pending();
        if self.cycles.get() >= self.cycle_end.get() && self.catch_up(pc) {
            return Err(ReturnAddressDropped(()));
        }
        self.instruction.set(pc);
        Ok(())
    }

    #[inline]
    pub fn charge(&self, master_clocks: i64) {
        self.pending.set(self.pending.get() + master_clocks);
    }

    /// The reference's refresh model, not a published 68000 timing: a long instruction, which ends `busy` master clocks
    /// after the last sync point, moves the deadline on without a charge.
    #[inline]
    pub fn refresh_skip(&self, busy: i64) {
        if self.cycles.get() + busy >= self.refresh_deadline.get() {
            self.refresh_deadline
                .set(self.refresh_deadline.get() + REFRESH_PERIOD_MCLK);
        }
    }

    #[inline]
    pub fn push(&self, value: u32) {
        self.a[7].set_long(self.a[7].long().wrapping_sub(4));
        bus::write_long(self.a[7].long(), value);
    }

    #[inline]
    pub fn rts(&self) -> Next {
        self.pc.set(bus::read_long(self.a[7].long()));
        self.a[7].advance(4);
        Ok(Exit { is_jump: false })
    }

    /// Goes on at `target`, as the original's instruction at `from` does.
    #[inline]
    pub fn jump(&self, target: u32, from: u32) -> Next {
        self.pc.set(target & ADDRESS_BITS);
        self.jump_from.set(from);
        self.jump_kind.set(b'j');
        Ok(Exit { is_jump: true })
    }

    /// Stops the program as the original's divide at `pc` would.
    pub fn divide_by_zero(&self, pc: u32) -> ! {
        self.instruction.set(pc);
        self.stop(pc, "division by zero")
    }

    #[inline]
    fn flag_result<T: Operand>(&self, result: u32) {
        self.n.set(result >> (T::BITS - 1) & 1 != 0);
        self.z.set(result << (32 - T::BITS) == 0);
    }

    /// The flags after a move, a test or a logic instruction with this result.
    #[inline]
    pub fn flags_move<T: Operand>(&self, result: T) {
        self.flag_result::<T>(result.zero_extended());
        self.v.set(false);
        self.c.set(false);
    }

    /// The flags after `left + right`.
    #[inline]
    pub fn flags_add<T: Operand>(&self, left: T, right: T) {
        let (left, right) = (left.zero_extended(), right.zero_extended());
        let sum = u64::from(left) + u64::from(right);
        let result = sum as u32;
        let is_carried = sum >> T::BITS != 0;
        self.x.set(is_carried);
        self.c.set(is_carried);
        self.v
            .set((left ^ result) & (right ^ result) & 1 << (T::BITS - 1) != 0);
        self.flag_result::<T>(result);
    }

    /// The flags after comparing: those of `left - right`, but X stays.
    #[inline]
    pub fn flags_cmp<T: Operand>(&self, left: T, right: T) {
        let (left, right) = (left.zero_extended(), right.zero_extended());
        let result = left.wrapping_sub(right);
        self.c.set(left < right);
        self.v
            .set((left ^ right) & (left ^ result) & 1 << (T::BITS - 1) != 0);
        self.flag_result::<T>(result);
    }

    /// The flags after `left - right`.
    #[inline]
    pub fn flags_sub<T: Operand>(&self, left: T, right: T) {
        self.flags_cmp(left, right);
        self.x.set(left.zero_extended() < right.zero_extended());
    }
}

#[inline]
pub const fn sign_extended(word: u16) -> u32 {
    word as i16 as u32
}

/// What `lea` or `movea.w` leaves in a register for an address in RAM: it extends the sign of the low word.
#[inline]
pub const fn short_address(address: u32) -> u32 {
    sign_extended(address as u16)
}

pub fn mulu_extra_cycles(factor: u16) -> i64 {
    2 * i64::from(factor.count_ones())
}

pub fn muls_extra_cycles(factor: u16) -> i64 {
    2 * i64::from((factor << 1 ^ factor).count_ones())
}

/// Must count as `m68k_divu_cycles` in m68k.h does.
pub fn divu_cycles(dividend: u32, divisor: u16) -> i64 {
    if divisor == 0 {
        return 38;
    }
    if dividend >> 16 >= u32::from(divisor) {
        return 10;
    }
    let high = u32::from(divisor) << 16;
    let mut remainder = dividend;
    let mut cycles = 76;
    for _ in 0..15 {
        let is_shifted_out = remainder >> 31 != 0;
        remainder <<= 1;
        if is_shifted_out {
            remainder = remainder.wrapping_sub(high);
        } else if remainder >= high {
            remainder -= high;
            cycles += 2;
        } else {
            cycles += 4;
        }
    }
    cycles
}

/// Must count as `m68k_divs_cycles` in m68k.h does.
pub fn divs_cycles(dividend: u32, divisor: u16) -> i64 {
    if divisor == 0 {
        return 38;
    }
    let (dividend, divisor) = (dividend as i32, i32::from(divisor as i16));
    let sign_cycles = if dividend < 0 { 14 } else { 12 };
    // The magnitude wraps as the reference's does, so the lowest number stays negative.
    let magnitude = dividend.wrapping_abs();
    if magnitude >> 16 >= divisor.abs() {
        return sign_cycles + 4;
    }
    let quotient = magnitude.wrapping_div(divisor.abs());
    let zeros = (quotient >> 1 & 0x7FFF).count_zeros() - 17;
    let divisor_cycles = match (divisor < 0, dividend < 0) {
        (true, _) => 0,
        (false, true) => 2,
        (false, false) => -2,
    };
    sign_cycles + 110 + divisor_cycles + 2 * i64::from(zeros)
}
