//! The translated game, as the linker or the web page puts it beside this library.

use std::slice;

use crate::abi;
use crate::host;
use crate::m68k::Cpu;

pub type Function = extern "C" fn(&Cpu);

#[repr(C)]
struct Entry {
    address: u32,
    function: Function,
}

unsafe extern "C" {
    #[link_name = "m68k_functab"]
    static ENTRIES: [Entry; 0];
    #[link_name = "m68k_functab_len"]
    static ENTRY_COUNT: u32;
    #[link_name = "m68k_defer_set"]
    static UNINTERRUPTIBLE: [u32; 0];
    #[link_name = "m68k_defer_len"]
    static UNINTERRUPTIBLE_COUNT: u32;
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

#[cfg(not(target_family = "wasm"))]
pub fn function_count() -> u32 {
    // SAFETY: the translator writes it, and nothing changes it.
    unsafe { ENTRY_COUNT }
}

pub fn function_at(address: u32) -> Option<Function> {
    // SAFETY: the translator writes the table and its length together.
    let entries = unsafe {
        slice::from_raw_parts((&raw const ENTRIES).cast::<Entry>(), ENTRY_COUNT as usize)
    };
    let index = entries.binary_search_by_key(&address, |entry| entry.address);
    index.ok().map(|index| entries[index].function)
}

/// Whether the hand-written version of the code at `address` cannot be interrupted there. Only the
/// build that the hand-written code is compared with lists any.
pub fn must_not_interrupt(address: u32) -> bool {
    // SAFETY: the translator writes the list and its length together.
    let listed = unsafe {
        slice::from_raw_parts(
            (&raw const UNINTERRUPTIBLE).cast::<u32>(),
            UNINTERRUPTIBLE_COUNT as usize,
        )
    };
    listed.binary_search(&address).is_ok()
}

pub fn report_trap(cpu: &Cpu, line: &str) -> ! {
    abi::announce_trap(line);
    host::write_trap_report(cpu, line);
    abi::exit_after_trap()
}
