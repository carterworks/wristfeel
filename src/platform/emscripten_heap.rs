//! In the web page Emscripten's allocator owns all memory: Rust's own would claim pages it also hands out.

use std::alloc::{GlobalAlloc, Layout};
use std::ffi::c_void;

unsafe extern "C" {
    fn memalign(align: usize, size: usize) -> *mut c_void;
    fn free(memory: *mut c_void);
}

struct EmscriptenHeap;

// SAFETY: memalign returns null or a block of the size and alignment asked for, and free takes it back.
// Emscripten's aligned_alloc refuses alignments below four bytes.
unsafe impl GlobalAlloc for EmscriptenHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: a layout's alignment is a power of two.
        unsafe { memalign(layout.align(), layout.size()).cast() }
    }

    unsafe fn dealloc(&self, memory: *mut u8, _layout: Layout) {
        // SAFETY: the caller passes what alloc returned.
        unsafe { free(memory.cast()) }
    }
}

#[global_allocator]
static HEAP: EmscriptenHeap = EmscriptenHeap;
