//! A program started from the command line as the host of the game.

use std::env;
use std::ffi::c_int;
use std::fs;
use std::path::PathBuf;
pub use std::process::exit as end_program;
use std::slice;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::abi;
use crate::frame_times::FrameNotes;
use crate::game::Entry;
use crate::jumps::{self, Jump};
use crate::movie::Movie;
use crate::options::{self, Options};
use crate::run;
use crate::trap_report::{self, Origin};
use crate::wav::WavWriter;
use crate::z80::DriverImage;
use crate::{session, signals, window};

pub use crate::frame_log::FrameLog;
pub use crate::session::note_trap;
pub use crate::trap_report::write as write_trap_report;

const EXIT_START_FAILED: i32 = 2;

unsafe extern "C" {
    #[link_name = "m68k_functab"]
    static ENTRIES: [Entry; 0];
    #[link_name = "m68k_functab_len"]
    static ENTRY_COUNT: u32;
    #[link_name = "m68k_defer_set"]
    static UNINTERRUPTIBLE: [u32; 0];
    #[link_name = "m68k_defer_len"]
    static UNINTERRUPTIBLE_COUNT: u32;
    #[link_name = "z80_driver_image"]
    static DRIVER: DriverImage;
    static plat_interactive: c_int;
    fn plat_take_frame_notes(notes: *mut FrameNotes);
}

pub fn entries() -> &'static [Entry] {
    // SAFETY: the translator writes the table and its length together.
    unsafe { slice::from_raw_parts((&raw const ENTRIES).cast(), ENTRY_COUNT as usize) }
}

pub fn uninterruptible() -> &'static [u32] {
    // SAFETY: the translator writes the list and its length together.
    unsafe {
        slice::from_raw_parts(
            (&raw const UNINTERRUPTIBLE).cast(),
            UNINTERRUPTIBLE_COUNT as usize,
        )
    }
}

pub fn driver() -> &'static DriverImage {
    // SAFETY: the generated code defines it, and it never changes.
    unsafe { &DRIVER }
}

struct Player {
    movie: Option<Movie>,
    wav: Option<WavWriter>,
}

static PLAYER: Mutex<Player> = Mutex::new(Player {
    movie: None,
    wav: None,
});

fn player() -> MutexGuard<'static, Player> {
    PLAYER.lock().unwrap_or_else(PoisonError::into_inner)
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
        session::guard();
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
    if is_interactive() && options.movie.is_none() {
        session::open(options.session_dir.as_deref());
    }
    session::start_running();
    trap_report::begin(Origin {
        movie: options.movie,
        out: options.out,
    });
}

pub fn note_jump(from: u32, to: u32, kind: u8) {
    jumps::note(Jump { from, to, kind });
}

pub fn buttons(port: c_int) -> u32 {
    let frame = abi::frames_done();
    if let Some(movie) = &player().movie {
        return if port == 0 { movie.buttons(frame) } else { 0 };
    }
    let buttons = window::buttons(port);
    if port == 0 {
        session::record(frame, buttons);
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

pub fn before_wait(frame: u32) {
    if !is_interactive() {
        return;
    }
    let mut notes = FrameNotes::default();
    // SAFETY: it fills in the notes.
    unsafe { plat_take_frame_notes(&raw mut notes) }
    session::finish_frame_work(frame, &notes);
}

pub fn after_wait(frames: u32) {
    if is_interactive() {
        session::start_frame_work(frames);
    }
}

pub fn quit_signal(frames: u32) -> Option<(i32, String)> {
    let (status, name) = signals::quit_request()?;
    Some((status, format!("signal {name} at frame {frames}")))
}

pub fn print_error(line: &str) {
    eprintln!("{line}");
}

pub fn exit(status: i32, reason: &str) -> ! {
    let wav = player().wav.take();
    if let Some(Err(problem)) = wav.map(WavWriter::finish) {
        eprintln!("ristar: the WAV file is incomplete: {problem}");
    }
    session::note_exit(status, reason);
    end_program(status)
}
