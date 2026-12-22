//! The calls to the system that Rust's own library does not offer.

use std::os::unix::process::parent_id;

/// Ends this process with its parent, and closes every file besides the three standard ones.
/// False when the parent has already ended.
pub fn belong_to_parent(parent: u32) -> bool {
    // SAFETY: both only change this process, and nothing in it holds a file yet.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::close_range(3, u32::MAX, 0);
    }
    parent_id() == parent
}

/// Runs no exit handlers: those of a stalled sound library could stall as well.
pub fn exit_at_once() -> ! {
    // SAFETY: any thread may end the process.
    unsafe { libc::_exit(0) }
}
