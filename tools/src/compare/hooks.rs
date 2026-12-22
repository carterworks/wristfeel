//! Where C and Rust meet. C calls these functions for memory and for whatever ends a function;
//! one that must not return unwinds through the C code back to [`call`].

use std::cell::Cell;
use std::convert::Infallible;
use std::ffi::{CStr, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::ptr;

use super::cpu::Cpu;
use super::machine::{Machine, Stop};
use super::session;

/// A function of the game.
pub type Function = unsafe extern "C-unwind" fn(*mut Cpu);

thread_local! {
    static RUNNING: Cell<*mut Machine> = const { Cell::new(ptr::null_mut()) };
}

/// Runs a function until it returns or `machine` stops it.
pub fn call(machine: &mut Machine, function: Function, cpu: &mut Cpu) -> Result<(), Stop> {
    RUNNING.set(machine);
    // SAFETY: `function` is one of the two the harness was linked with, and takes the processor's state.
    let result = catch_unwind(AssertUnwindSafe(|| unsafe { function(cpu) }));
    RUNNING.set(ptr::null_mut());
    result.map_err(|cause| match cause.downcast::<Stop>() {
        Ok(stop) => *stop,
        Err(panic) => resume_unwind(panic),
    })
}

/// The program that `ristar-dev verify` links ends with what this returns.
#[unsafe(no_mangle)]
extern "C" fn ristar_compare(original: Function, rewrite: Function) -> c_int {
    match session::run([original, rewrite]) {
        Ok(is_same) => c_int::from(!is_same),
        Err(error) => {
            eprintln!("{error:#}");
            2
        }
    }
}

fn stop(why: Stop) -> ! {
    resume_unwind(Box::new(why))
}

fn with<T>(act: impl FnOnce(&mut Machine) -> Result<T, Stop>) -> T {
    // SAFETY: `call` holds the only reference to the machine, and does not use it while a function runs.
    let machine = unsafe { RUNNING.get().as_mut() };
    match machine.map_or(Err(Stop::Left), act) {
        Ok(value) => value,
        Err(why) => stop(why),
    }
}

fn leave(act: impl FnOnce(&mut Machine) -> Stop) -> ! {
    match with::<Infallible>(|machine| Err(act(machine))) {}
}

#[unsafe(no_mangle)]
extern "C-unwind" fn rd8(address: u32) -> u8 {
    with(|machine| machine.read(address, 1)) as u8
}

#[unsafe(no_mangle)]
extern "C-unwind" fn rd16(address: u32) -> u16 {
    with(|machine| machine.read(address, 2)) as u16
}

#[unsafe(no_mangle)]
extern "C-unwind" fn rd32(address: u32) -> u32 {
    with(|machine| machine.read(address, 4))
}

#[unsafe(no_mangle)]
extern "C-unwind" fn wr8(address: u32, value: u8) {
    with(|machine| machine.write(address, 1, u32::from(value)));
}

#[unsafe(no_mangle)]
extern "C-unwind" fn wr16(address: u32, value: u16) {
    with(|machine| machine.write(address, 2, u32::from(value)));
}

#[unsafe(no_mangle)]
extern "C-unwind" fn wr32(address: u32, value: u32) {
    with(|machine| machine.write(address, 4, value));
}

#[unsafe(no_mangle)]
extern "C-unwind" fn m68k_sync(cpu: &Cpu, pc: u32) -> c_int {
    with(|machine| machine.sync(cpu, pc));
    0
}

#[unsafe(no_mangle)]
extern "C-unwind" fn m68k_jump(cpu: &Cpu) -> ! {
    leave(|machine| machine.jump(cpu))
}

#[unsafe(no_mangle)]
extern "C-unwind" fn m68k_trap(_: &Cpu, pc: u32, reason: *const c_char) -> ! {
    // SAFETY: every caller passes a string literal.
    let is_divide = unsafe { CStr::from_ptr(reason) } == c"division by zero";
    leave(|machine| machine.trap(pc, is_divide))
}

/// What a rewrite in Rust calls to stop at a divide.
#[unsafe(no_mangle)]
extern "C-unwind" fn verify_divide_by_zero(_: &Cpu, pc: u32) -> ! {
    leave(|machine| machine.trap(pc, true))
}

#[unsafe(no_mangle)]
extern "C-unwind" fn verify_leaf_original_insn(cpu: &Cpu, pc: u32) {
    with(|machine| machine.insn(cpu, pc));
}

#[unsafe(no_mangle)]
extern "C-unwind" fn verify_leaf_original_exit(cpu: &Cpu, target: u32) -> ! {
    leave(|machine| machine.leave_original(cpu, target))
}

/// A sanitized rewrite calls this in each of its basic blocks.
#[unsafe(no_mangle)]
extern "C-unwind" fn __sanitizer_cov_trace_pc_guard(_: *const u32) {
    with(Machine::block);
}

#[unsafe(no_mangle)]
extern "C" fn __sanitizer_cov_trace_pc_guard_init(_: *const u32, _: *const u32) {}
