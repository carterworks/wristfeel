//! The translated game, as the linker or the web page puts it beside this library.

use crate::abi;
use crate::host;
use crate::m68k::Cpu;

pub type Function = extern "C" fn(&Cpu);

#[repr(C)]
pub struct Entry {
    address: u32,
    function: Function,
}

/// The game runs on one thread, which is all that a cell needs.
#[repr(transparent)]
pub struct OneThread<T>(T);

impl<T> OneThread<T> {
    pub const fn new(value: T) -> Self {
        Self(value)
    }
}

// SAFETY: the program starts no thread that uses these.
unsafe impl<T> Sync for OneThread<T> {}

impl<T> std::ops::Deref for OneThread<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

#[unsafe(export_name = "g_cpu")]
pub static CPU: OneThread<Cpu> = OneThread(Cpu::powered_off());

pub fn function_at(address: u32) -> Option<Function> {
    let entries = host::entries();
    let index = entries.binary_search_by_key(&address, |entry| entry.address);
    index.ok().map(|index| entries[index].function)
}

/// Whether the hand-written version of the code at `address` cannot be interrupted there. Only the
/// build that the hand-written code is compared with lists any.
pub fn must_not_interrupt(address: u32) -> bool {
    host::uninterruptible().binary_search(&address).is_ok()
}

pub fn report_trap(cpu: &Cpu, line: &str) -> ! {
    abi::announce_trap(line);
    host::write_trap_report(cpu, line);
    abi::exit_after_trap()
}
