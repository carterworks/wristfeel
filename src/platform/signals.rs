//! The parts of ending a program that only the C library offers.

use std::io::{self, Write};
use std::sync::atomic::{AtomicI32, Ordering};
use std::{mem, ptr};

use crate::session;

const EXIT_SIGNAL_BASE: i32 = 128;
const CRASHES: [i32; 5] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGFPE,
    libc::SIGILL,
    libc::SIGABRT,
];

/// The signal that asked the running game to quit, or 0.
static QUIT_SIGNAL: AtomicI32 = AtomicI32::new(0);

fn name(signal: i32) -> &'static str {
    match signal {
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGILL => "SIGILL",
        libc::SIGABRT => "SIGABRT",
        libc::SIGINT => "SIGINT",
        libc::SIGTERM => "SIGTERM",
        _ => "an unexpected signal",
    }
}

pub fn quit_request() -> Option<(i32, &'static str)> {
    let signal = QUIT_SIGNAL.load(Ordering::Relaxed);
    (signal != 0).then(|| (EXIT_SIGNAL_BASE + signal, name(signal)))
}

/// The first request ends the game after its frame. Before the game runs, or if it is asked again, it ends here.
extern "C" fn quit(signal: i32) {
    if session::is_running() && QUIT_SIGNAL.load(Ordering::Relaxed) == 0 {
        QUIT_SIGNAL.store(signal, Ordering::Relaxed);
        return;
    }
    session::end_by_signal(name(signal));
    // SAFETY: any thread may end the program. The exit handlers must not run inside a signal handler.
    unsafe { libc::_exit(EXIT_SIGNAL_BASE + signal) }
}

extern "C" fn crash(signal: i32, info: *mut libc::siginfo_t, _context: *mut libc::c_void) {
    session::end_by_signal(name(signal));
    // SAFETY: the system passes a valid description of the signal.
    let was_sent = unsafe { (*info).si_code <= 0 };
    // The default action is back. A fault happens again on return, so that a core dump shows where; a signal
    // that kill() or abort() sent has to be raised again.
    if was_sent || signal == libc::SIGABRT {
        // SAFETY: any code may raise a signal.
        unsafe { libc::raise(signal) };
    }
}

extern "C" fn print_exit_line() {
    session::end();
}

/// Must run before anything else asks to be called at the exit, so that the exit line is the last one printed.
pub fn guard() {
    let crash = crash as extern "C" fn(i32, *mut libc::siginfo_t, *mut libc::c_void);
    for signal in CRASHES {
        handle(
            signal,
            crash as usize,
            libc::SA_SIGINFO | libc::SA_RESETHAND,
        );
    }
    let quit = quit as extern "C" fn(i32);
    for signal in [libc::SIGINT, libc::SIGTERM] {
        handle(signal, quit as usize, 0);
    }
    // SAFETY: the function takes nothing and returns nothing.
    unsafe { libc::atexit(print_exit_line) };
}

fn handle(signal: i32, handler: libc::sighandler_t, flags: i32) {
    // SAFETY: a zeroed description is valid, with an empty mask. The handlers only read and write atomics and
    // write to open files, all of which a signal handler may do.
    unsafe {
        let mut action: libc::sigaction = mem::zeroed();
        action.sa_sigaction = handler;
        action.sa_flags = flags;
        libc::sigaction(signal, &raw const action, ptr::null_mut());
    }
}

/// Without the lock and buffer of `std::io::stderr`, which a signal may have interrupted.
pub struct StandardError;

impl Write for StandardError {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // SAFETY: the pointer and the length are those of a slice.
        let count = unsafe { libc::write(libc::STDERR_FILENO, bytes.as_ptr().cast(), bytes.len()) };
        usize::try_from(count).map_err(|_| io::Error::last_os_error())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// As "2026-01-31 23:59:59".
pub fn local_time() -> String {
    // SAFETY: both calls only fill in what they are given, and a zeroed time is valid.
    let time = unsafe {
        let now = libc::time(ptr::null_mut());
        let mut time: libc::tm = mem::zeroed();
        libc::localtime_r(&raw const now, &raw mut time);
        time
    };
    let (year, month) = (time.tm_year + 1900, time.tm_mon + 1);
    let (day, hour, minute, second) = (time.tm_mday, time.tm_hour, time.tm_min, time.tm_sec);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

pub fn clock_ms(clock: libc::clockid_t) -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: it fills in the time.
    unsafe { libc::clock_gettime(clock, &raw mut time) };
    time.tv_sec as f64 * 1000.0 + time.tv_nsec as f64 / 1e6
}
