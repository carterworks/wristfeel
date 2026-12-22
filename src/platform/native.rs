//! A program started from the command line as the host of the game.

use std::env;
use std::ffi::{CStr, CString, OsString, c_char, c_int, c_uint};
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::abi::{self, FRAMES_DONE};
use crate::m68k::Cpu;
use crate::movie::Movie;
use crate::options::{self, Options};
use crate::run;
use crate::wav::WavWriter;
use crate::window;

pub use crate::frame_log::FrameLog;

const EXIT_START_FAILED: i32 = 2;
const EXIT_SIGNAL_BASE: i32 = 128;

#[repr(C)]
#[derive(Default)]
struct FrameNotes {
    audio_refills: c_uint,
    audio_dropped: c_uint,
    queued_before: c_uint,
    queued_after: c_uint,
    events: c_uint,
    events_ms: f64,
    present_ms: f64,
}

unsafe extern "C" {
    static plat_interactive: c_int;
    fn plat_take_frame_notes(notes: *mut FrameNotes);
    fn session_guard();
    fn session_open(directory: *const c_char) -> c_int;
    fn session_record(frame: c_uint, buttons: c_uint);
    fn session_running();
    fn session_frames_done(frames: c_uint);
    fn session_quit_signal() -> c_int;
    fn session_signal_name(signal: c_int) -> *const c_char;
    fn session_note_exit(status: c_int, reason: *const c_char);
    fn session_note_trap(line: *const c_char);
    fn session_frame_timing(frame: c_uint, work_ms: f64, cpu_ms: f64, notes: *const FrameNotes);
    fn trap_report_begin(movie: *const c_char, out: *const c_char);
    fn trap_report_write(cpu: &Cpu, line: *const c_char);
}

struct Player {
    movie: Option<Movie>,
    wav: Option<WavWriter>,
    /// The first frame also loads the game, so it is not timed.
    frame_started: Option<Moment>,
}

static PLAYER: Mutex<Player> = Mutex::new(Player {
    movie: None,
    wav: None,
    frame_started: None,
});

fn player() -> MutexGuard<'static, Player> {
    PLAYER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The processor time of the thread beside the time of day tells a busy frame from one in which the game
/// was not running, because another program had the processor or a call blocked.
#[derive(Clone, Copy)]
struct Moment {
    wall_ms: f64,
    cpu_ms: f64,
}

impl Moment {
    fn now() -> Self {
        Self {
            wall_ms: clock_ms(libc::CLOCK_MONOTONIC),
            cpu_ms: clock_ms(libc::CLOCK_THREAD_CPUTIME_ID),
        }
    }
}

fn clock_ms(clock: libc::clockid_t) -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: it fills in the time.
    unsafe { libc::clock_gettime(clock, &raw mut time) };
    time.tv_sec as f64 * 1000.0 + time.tv_nsec as f64 / 1e6
}

fn c_string(text: impl Into<Vec<u8>>) -> CString {
    CString::new(text).unwrap_or_default()
}

fn c_path(path: Option<PathBuf>) -> Option<CString> {
    path.map(|path| c_string(OsString::from(path).into_vec()))
}

/// Whether a player sits in front of it.
fn is_interactive() -> bool {
    // SAFETY: it is a constant of the program.
    unsafe { plat_interactive != 0 }
}

#[unsafe(no_mangle)]
extern "C" fn ristar_main() -> ! {
    let is_interactive = is_interactive();
    if is_interactive {
        // SAFETY: nothing else handles the signals it takes.
        unsafe { session_guard() }
    }
    let options =
        options::parse(env::args_os().skip(1), is_interactive).unwrap_or_else(|problem| {
            eprint!("{problem}\n{}", options::usage(is_interactive));
            exit(
                EXIT_START_FAILED,
                "bad command line (the option list is above)",
            )
        });
    if let Err(problem) = start(options) {
        eprintln!("{problem}");
        exit(EXIT_START_FAILED, &format!("start-up failed: {problem}"))
    }
    abi::start_console()
}

fn start(options: Options) -> Result<(), String> {
    let cannot = |action: &str, path: &PathBuf| format!("cannot {action} {}", path.display());

    let rom = fs::read(&options.rom).map_err(|_| cannot("read ROM image", &options.rom))?;
    abi::load_rom(&rom);
    if let Some(path) = &options.wav {
        let wav = WavWriter::create(path).map_err(|_| cannot("write WAV file", path))?;
        player().wav = Some(wav);
    }
    if let Some(path) = &options.movie {
        let movie = Movie::load(path).map_err(|_| cannot("read movie", path))?;
        player().movie = Some(movie);
    }
    let log = options.out.as_ref().map(|directory| {
        let log = FrameLog::create(directory, options.frame_every);
        log.map_err(|_| cannot("write run directory", directory))
    });
    run::begin(log.transpose()?, options.frames);
    if !window::open(options.scale, options.keeps_keyboard) {
        return Err("cannot initialise the platform backend".into());
    }
    start_session(options);
    Ok(())
}

fn start_session(options: Options) {
    let directory = c_path(options.session_dir);
    let is_recorded = is_interactive() && options.movie.is_none();
    // The trap report keeps both for as long as the program runs.
    let [movie, out] = [options.movie, options.out]
        .map(|path| c_path(path).map_or(null(), |path| path.into_raw().cast_const()));
    // SAFETY: each path is null or a string that lives as long as it is used.
    unsafe {
        if is_recorded {
            session_open(directory.as_ref().map_or(null(), |path| path.as_ptr()));
        }
        session_running();
        trap_report_begin(movie, out);
    }
}

pub fn buttons(port: c_int) -> u32 {
    let frame = FRAMES_DONE.load(Ordering::Relaxed);
    if let Some(movie) = &player().movie {
        return if port == 0 { movie.buttons(frame) } else { 0 };
    }
    let buttons = window::buttons(port);
    if port == 0 {
        // SAFETY: it only writes to the session's own file.
        unsafe { session_record(frame, buttons) }
    }
    buttons
}

pub fn record_sound(samples: &[[i16; 2]]) {
    let mut player = player();
    if let Some(Err(problem)) = player.wav.as_mut().map(|wav| wav.write(samples)) {
        eprintln!("ristar: the WAV file is incomplete: {problem}");
        player.wav = None;
    }
}

/// The work of a frame runs from the end of one wait for the sound device to the start of the next.
pub fn before_wait(frame: u32) {
    if !is_interactive() {
        return;
    }
    let mut notes = FrameNotes::default();
    // SAFETY: it fills in the notes.
    unsafe { plat_take_frame_notes(&raw mut notes) }
    if let Some(started) = player().frame_started {
        let now = Moment::now();
        let work_ms = now.wall_ms - started.wall_ms;
        let cpu_ms = now.cpu_ms - started.cpu_ms;
        // SAFETY: it only reads the notes.
        unsafe { session_frame_timing(frame, work_ms, cpu_ms, &raw const notes) }
    }
}

pub fn after_wait(frames: u32) {
    if is_interactive() {
        player().frame_started = Some(Moment::now());
        // SAFETY: it only stores the number.
        unsafe { session_frames_done(frames) }
    }
}

pub fn quit_signal(frames: u32) -> Option<(i32, String)> {
    // SAFETY: it only reads what the signal handler noted.
    let signal = unsafe { session_quit_signal() };
    if signal == 0 {
        return None;
    }
    // SAFETY: every signal has a name, a constant string.
    let name = unsafe { CStr::from_ptr(session_signal_name(signal)) }.to_string_lossy();
    let reason = format!("signal {name} at frame {frames}");
    Some((EXIT_SIGNAL_BASE + signal, reason))
}

pub fn note_trap(line: &str) {
    // SAFETY: it copies the string.
    unsafe { session_note_trap(c_string(line).as_ptr()) }
}

pub fn write_trap_report(cpu: &Cpu, line: &str) {
    // SAFETY: it only reads the state of the machine, and writes a file.
    unsafe { trap_report_write(cpu, c_string(line).as_ptr()) }
}

pub fn exit(status: i32, reason: &str) -> ! {
    let wav = player().wav.take();
    if let Some(Err(problem)) = wav.map(WavWriter::finish) {
        eprintln!("ristar: the WAV file is incomplete: {problem}");
    }
    // SAFETY: it copies the string.
    unsafe { session_note_exit(status, c_string(reason).as_ptr()) }
    abi::exit_with(status)
}
