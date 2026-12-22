//! The 68000 around the translated code: interrupts, jumps to computed addresses, and traps.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int};

use crate::abi;
use crate::game;

const REFRESH_PERIOD_MCLK: i64 = 128 * 7;
const REFRESH_COST_MCLK: i64 = 2 * 7;
const INTERRUPT_VECTORS: u32 = 0x60;
const ADDRESS_BITS: u32 = 0xFF_FFFF;
/// A real reset leaves the flags undefined; the reference emulator starts with Z set.
const FLAGS_AFTER_RESET: u16 = 0x04;
const KEPT_TRANSFERS: usize = 32;

/// Must match `struct cpu` in m68k.h. The game changes it behind Rust's back, hence the cells.
#[repr(C)]
pub struct Cpu {
    d: [Cell<u32>; 8],
    a: [Cell<u32>; 8],
    pc: Cell<u32>,
    user_stack: Cell<u32>,
    x: Cell<u8>,
    n: Cell<u8>,
    z: Cell<u8>,
    v: Cell<u8>,
    c: Cell<u8>,
    interrupt_mask: Cell<u8>,
    is_supervisor: Cell<u8>,
    pub irq: Cell<u8>,
    /// Master clocks since the start of the frame.
    pub cycles: Cell<i64>,
    pub cycle_end: Cell<i64>,
    pending: Cell<i64>,
    pub refresh_deadline: Cell<i64>,
    instruction: Cell<u32>,
    jump_from: Cell<u32>,
    jump_kind: Cell<u8>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Transfer {
    from: u32,
    to: u32,
    kind: u8,
}

/// The last jumps to computed addresses, for the trap report. Must match trap_log.h.
#[repr(C)]
pub struct Transfers {
    kept: [Cell<Transfer>; KEPT_TRANSFERS],
    count: Cell<u32>,
}

impl Transfers {
    pub const fn none() -> Self {
        Self {
            kept: [const {
                Cell::new(Transfer {
                    from: 0,
                    to: 0,
                    kind: 0,
                })
            }; KEPT_TRANSFERS],
            count: Cell::new(0),
        }
    }

    fn note(&self, transfer: Transfer) {
        let count = self.count.get();
        self.kept[count as usize % KEPT_TRANSFERS].set(transfer);
        self.count.set(count.wrapping_add(1));
    }
}

impl Cpu {
    pub const fn powered_off() -> Self {
        Self {
            d: [const { Cell::new(0) }; 8],
            a: [const { Cell::new(0) }; 8],
            pc: Cell::new(0),
            user_stack: Cell::new(0),
            x: Cell::new(0),
            n: Cell::new(0),
            z: Cell::new(0),
            v: Cell::new(0),
            c: Cell::new(0),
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

    pub fn target(&self) -> u32 {
        self.pc.get() & ADDRESS_BITS
    }

    fn set_flags(&self, flags: u16) {
        for (bit, flag) in [&self.c, &self.v, &self.z, &self.n, &self.x]
            .into_iter()
            .enumerate()
        {
            flag.set((flags >> bit & 1) as u8);
        }
    }

    fn status(&self) -> u16 {
        let flags = [&self.x, &self.n, &self.z, &self.v, &self.c];
        let flags = flags
            .into_iter()
            .fold(0, |bits, flag| bits << 1 | u16::from(flag.get()));
        u16::from(self.is_supervisor.get()) << 13
            | u16::from(self.interrupt_mask.get()) << 8
            | flags
    }

    fn start(&self) -> ! {
        self.is_supervisor.set(1);
        self.interrupt_mask.set(7);
        self.set_flags(FLAGS_AFTER_RESET);
        self.a[7].set(abi::read_long(0));
        self.pc.set(abi::read_long(4) & ADDRESS_BITS);
        loop {
            if let Some(function) = game::function_at(self.target()) {
                function(self);
            } else {
                self.jump_kind.set(b'r');
                self.stop_at_unknown_target();
            }
        }
    }

    fn set_status(&self, status: u16) {
        let is_tracing = status & 0x8000 != 0;
        let is_supervisor = status & 0x2000 != 0;
        if is_tracing {
            self.stop(self.instruction.get(), "trace mode");
        }
        self.is_supervisor.set(is_supervisor.into());
        self.interrupt_mask.set((status >> 8 & 7) as u8);
        self.set_flags(status);
        if !is_supervisor {
            self.stop(self.instruction.get(), "left supervisor mode");
        }
    }

    fn settle_pending(&self) {
        self.cycles.set(self.cycles.get() + self.pending.take());
    }

    fn refresh_memory(&self) {
        let now = self.cycles.get();
        if now >= self.refresh_deadline.get() {
            self.refresh_deadline.set(now + REFRESH_PERIOD_MCLK);
            self.cycles.set(now + REFRESH_COST_MCLK);
        }
    }

    /// Lets the machine catch up before the instruction at `pc`. Returns whether an interrupt
    /// handler dropped the caller's return address, so that the caller must return at once.
    fn catch_up(&self, pc: u32) -> bool {
        self.pc.set(pc);
        if game::must_not_interrupt(pc & ADDRESS_BITS) {
            return false;
        }
        loop {
            self.settle_pending();
            if self.cycles.get() >= self.cycle_end.get() {
                abi::catch_up();
            }
            if self.irq.get() <= self.interrupt_mask.get() {
                self.refresh_memory();
                return false;
            }
            if self.interrupt(pc, false) {
                return true;
            }
        }
    }

    fn enter_interrupt(&self, return_to: u32, is_inside_instruction: bool) {
        let level = self.irq.get();
        let status = self.status();
        self.a[7].set(self.a[7].get().wrapping_sub(4));
        abi::write_long(self.a[7].get(), return_to);
        self.a[7].set(self.a[7].get().wrapping_sub(2));
        abi::write_bus_word(self.a[7].get(), status);
        self.interrupt_mask.set(level);
        abi::acknowledge_interrupt();
        let accepted_at = self.cycles.get();
        self.cycles
            .set(accepted_at + interrupt_entry_mclk(accepted_at));
        self.settle_pending();
        if !is_inside_instruction {
            self.refresh_memory();
            self.cycle_end
                .set(self.cycle_end.get().max(self.cycles.get() + 1));
        }
        self.jump_from.set(return_to);
        self.jump_kind.set(b'v');
        let vector = INTERRUPT_VECTORS + 4 * u32::from(level);
        self.pc.set(abi::read_long(vector) & ADDRESS_BITS);
    }

    /// Runs the handler. Returns whether it dropped the return address instead of using it.
    fn interrupt(&self, return_to: u32, is_inside_instruction: bool) -> bool {
        let return_slot = self.a[7].get().wrapping_sub(4) & ADDRESS_BITS;
        self.enter_interrupt(return_to, is_inside_instruction);
        self.jump_target()(self);
        while self.target() != return_to & ADDRESS_BITS {
            if self.a[7].get() & ADDRESS_BITS > return_slot {
                self.jump_from.set(self.instruction.get());
                self.jump_kind.set(b'u');
                return true;
            }
            let Some(function) = game::function_at(self.target()) else {
                let target = self.target();
                let reason = format!("interrupt handler returned to {target:06X} instead");
                self.stop(return_to, &reason);
            };
            function(self);
        }
        self.settle_pending();
        false
    }

    fn jump_target(&self) -> game::Function {
        game::TRANSFERS.note(Transfer {
            from: self.jump_from.get(),
            to: self.target(),
            kind: self.jump_kind.get(),
        });
        let function = game::function_at(self.target());
        function.unwrap_or_else(|| self.stop_at_unknown_target())
    }

    fn stop(&self, pc: u32, reason: &str) -> ! {
        let pc = pc & ADDRESS_BITS;
        game::report_trap(self, &format!("TRAP pc={pc:06X}: {reason}"))
    }

    fn stop_at_unknown_target(&self) -> ! {
        let (to, from) = (self.target(), self.jump_from.get());
        let kind = char::from(self.jump_kind.get());
        let line = format!("UNKNOWN TARGET {to:06X} from {from:06X} kind {kind}");
        game::report_trap(self, &line)
    }
}

const fn interrupt_entry_mclk(accepted_at: i64) -> i64 {
    let phase = accepted_at / 7 % 10;
    (50 + (10 - phase) % 10) * 7
}

#[unsafe(no_mangle)]
extern "C" fn m68k_start(cpu: &Cpu) -> ! {
    cpu.start()
}

#[unsafe(no_mangle)]
extern "C" fn m68k_set_sr(cpu: &Cpu, status: u16) {
    cpu.set_status(status);
}

#[unsafe(no_mangle)]
extern "C" fn m68k_sync(cpu: &Cpu, pc: u32) -> c_int {
    cpu.catch_up(pc).into()
}

#[unsafe(no_mangle)]
extern "C" fn m68k_irq_in_insn(cpu: &Cpu, return_to: u32) -> c_int {
    cpu.interrupt(return_to, true).into()
}

/// The generated `m68k_jump` jumps to what this returns, because stable Rust cannot promise a tail call.
#[unsafe(no_mangle)]
extern "C" fn m68k_jump_target(cpu: &Cpu) -> game::Function {
    cpu.jump_target()
}

#[unsafe(no_mangle)]
extern "C" fn m68k_resume(cpu: &Cpu) -> c_int {
    let function = game::function_at(cpu.target());
    if let Some(function) = function {
        function(cpu);
    }
    function.is_some().into()
}

/// # Safety
/// `reason` must be a string.
#[unsafe(no_mangle)]
unsafe extern "C" fn m68k_trap(cpu: &Cpu, pc: u32, reason: *const c_char) -> ! {
    // SAFETY: the caller passes a string.
    let reason = unsafe { CStr::from_ptr(reason) };
    cpu.stop(pc, &reason.to_string_lossy())
}
