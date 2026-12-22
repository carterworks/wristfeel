//! The player's session: a movie of the inputs, a log of the sound's gaps, and one last line that says why the
//! game ended. Nothing is recorded or printed unless `guard` and `open` have run.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::{env, process};

use crate::abi::StandardError;
use crate::frame_times::{FRAME_BUDGET_MS, FrameNotes, FrameTimes};
use crate::movie;
use crate::run::EXIT_QUIT;
use crate::signals;

const KEPT: usize = 20;

struct Recording {
    movie: File,
    movie_path: PathBuf,
    sound: Option<(File, PathBuf)>,
}

struct Notes {
    last_buttons: Option<u32>,
    times: FrameTimes,
    exit: Option<(i32, String)>,
    trap: Option<String>,
    trap_report: Option<PathBuf>,
}

// What a signal handler reads is outside the lock, which the interrupted code may hold.
static RECORDING: OnceLock<Recording> = OnceLock::new();
static IS_CLOSED: AtomicBool = AtomicBool::new(false);
static IS_RUNNING: AtomicBool = AtomicBool::new(false);
static IS_GUARDED: AtomicBool = AtomicBool::new(false);
static FRAMES: AtomicU32 = AtomicU32::new(0);
static SOUND_REFILLS: AtomicU32 = AtomicU32::new(0);

static NOTES: Mutex<Notes> = Mutex::new(Notes {
    last_buttons: None,
    times: FrameTimes::NONE,
    exit: None,
    trap: None,
    trap_report: None,
});

fn notes() -> MutexGuard<'static, Notes> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn recording() -> Option<&'static Recording> {
    let recording = RECORDING.get();
    recording.filter(|_| !IS_CLOSED.load(Ordering::Relaxed))
}

pub fn guard() {
    IS_GUARDED.store(true, Ordering::Relaxed);
    signals::guard();
}

/// Beside the program, or in the build directory when the system does not say where the program is.
pub fn program_directory() -> PathBuf {
    let program = env::current_exe().ok();
    let directory = program.as_deref().and_then(Path::parent);
    directory.unwrap_or(Path::new("build")).into()
}

/// In the repository, whose build directory holds the program. No build step touches it, unlike build/.
fn default_directory() -> PathBuf {
    let program = program_directory();
    let repository = program.parent().unwrap_or(Path::new(""));
    repository.join("local/sessions")
}

/// The start of a name such as "20260131-235959-1234.movie".
pub fn stamp(time: &str) -> String {
    let digits: String = time.replace(['-', ':'], "").replace(' ', "-");
    format!("{digits}-{}", process::id())
}

fn is_stamped(name: &str, suffix: &str) -> bool {
    let Some(stamp) = name.strip_suffix(suffix) else {
        return false;
    };
    stamp.len() > 16
        && stamp.bytes().enumerate().all(|(place, byte)| match place {
            8 | 15 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// Makes room for one more file of that kind.
pub fn keep_newest(directory: &Path, suffix: &str) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|name| is_stamped(name, suffix)).collect();
    names.sort_unstable();
    names.truncate(names.len().saturating_sub(KEPT - 1));
    for name in names {
        if let Err(problem) = fs::remove_file(directory.join(&name)) {
            eprintln!("ristar: session: cannot remove the old {name}: {problem}");
        }
    }
}

pub fn open(directory: Option<&Path>) {
    let directory = directory.map_or_else(default_directory, Path::to_path_buf);
    if let Err(problem) = fs::create_dir_all(&directory) {
        let directory = directory.display();
        eprintln!("ristar: session: not recorded: cannot create {directory}: {problem}");
        return;
    }
    keep_newest(&directory, ".movie");
    let started = signals::local_time();
    let movie_path = directory.join(format!("{}.movie", stamp(&started)));
    let movie = match create(&movie_path, &movie_header(&started)) {
        Ok(movie) => movie,
        Err(problem) => {
            let path = movie_path.display();
            eprintln!("ristar: session: not recorded: cannot create {path}: {problem}");
            return;
        }
    };
    let shown = movie_path.display();
    eprintln!("ristar: session: recording inputs to {shown}");
    let sound = open_sound_log(&directory, &movie_path, &started);
    RECORDING.get_or_init(|| Recording {
        movie,
        movie_path,
        sound,
    });
}

fn create(path: &Path, header: &str) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .append(true)
        .create_new(true)
        .open(path)?;
    file.write_all(header.as_bytes())?;
    Ok(file)
}

fn movie_header(started: &str) -> String {
    format!(
        "# ristar session started {started}, pid {}: player 1's pad as the game sampled it,\n\
         # one line per change. Replay: build/ristar-headless --rom rom/ristar.md --movie THIS_FILE\n\
         # --frames N with N from the frames: line at the end (absent after a kill: the last\n\
         # line holds until then).\n",
        process::id()
    )
}

/// Failing here costs only a diagnosis, so the game goes on.
fn open_sound_log(directory: &Path, movie: &Path, started: &str) -> Option<(File, PathBuf)> {
    keep_newest(directory, ".audio");
    let header = format!(
        "# ristar audio log, session started {started}, pid {}.\n\
         # One line per audio refill (the sound device ran dry: an audible gap) and per frame\n\
         # whose work took longer than the {FRAME_BUDGET_MS:.2} ms frame budget; totals at the end. Times in ms,\n\
         # audio queue levels in 48 kHz sample frames (the game aims at 3072).\n",
        process::id()
    );
    let path = movie.with_extension("audio");
    match create(&path, &header) {
        Ok(file) => Some((file, path)),
        Err(problem) => {
            let path = path.display();
            eprintln!("ristar: session: no audio log: cannot create {path}: {problem}");
            None
        }
    }
}

pub fn movie_path() -> Option<&'static Path> {
    recording().map(|recording| recording.movie_path.as_path())
}

/// Losing part of a recording never stops the game.
fn append(mut file: &File, text: &str) {
    let _ = file.write_all(text.as_bytes());
}

pub fn record(frame: u32, buttons: u32) {
    let Some(recording) = recording() else {
        return;
    };
    let mut notes = notes();
    if notes.last_buttons.replace(buttons) == Some(buttons) {
        return;
    }
    let line = format!("{frame} {}\n", movie::letters(buttons));
    notes
        .times
        .measure_write(|| append(&recording.movie, &line));
}

pub fn start_running() {
    IS_RUNNING.store(true, Ordering::Relaxed);
}

pub fn is_running() -> bool {
    IS_RUNNING.load(Ordering::Relaxed)
}

pub fn finish_frame_work(frame: u32, about: &FrameNotes) {
    let lines = notes().times.finish_work(frame, about);
    if let Some((file, _)) = recording().and_then(|recording| recording.sound.as_ref()) {
        SOUND_REFILLS.fetch_add(about.audio_refills, Ordering::Relaxed);
        append(file, &lines);
    }
}

pub fn start_frame_work(frames_done: u32) {
    notes().times.start_work();
    FRAMES.store(frames_done, Ordering::Relaxed);
}

pub fn note_exit(status: i32, reason: &str) {
    notes().exit = Some((status, reason.into()));
}

pub fn note_trap(line: &str) {
    let prefix = if line.starts_with("TRAP ") {
        ""
    } else {
        "TRAP "
    };
    notes().trap = Some(format!("{prefix}{line}"));
}

/// Whether the exit line will name the report.
pub fn note_trap_report(path: PathBuf) -> bool {
    notes().trap_report = Some(path);
    IS_GUARDED.load(Ordering::Relaxed)
}

/// A signal handler calls this, so it must not allocate or lock.
pub fn end_by_signal(signal: &str) {
    // There is nobody left to tell that a write failed.
    let _ = write_signal_exit(signal);
}

fn write_signal_exit(signal: &str) -> io::Result<()> {
    let frames = FRAMES.load(Ordering::Relaxed);
    let refills = SOUND_REFILLS.load(Ordering::Relaxed);
    let mut line = StandardError;
    write!(line, "ristar: exit: signal {signal}")?;
    if is_running() {
        write!(line, " at frame {frames}")?;
    } else {
        write!(line, " during start-up")?;
    }
    if let Some(recording) = recording() {
        let path = recording.movie_path.display();
        write!(line, "; inputs recorded in {path}")?;
        let mut movie = &recording.movie;
        write!(movie, "# exit: signal {signal}\n# frames: {frames}\n")?;
        if let Some((mut file, path)) = recording.sound.as_ref().map(|(file, path)| (file, path)) {
            if refills > 0 {
                let plural = if refills == 1 { "" } else { "s" };
                let path = path.display();
                write!(line, "; {refills} audio refill{plural}, see {path}")?;
            }
            writeln!(
                file,
                "# totals: {refills} audio refill(s); exit by signal {signal}"
            )?;
        }
    }
    writeln!(line)
}

/// The last thing the program does.
pub fn end() {
    let notes = notes();
    let refills = SOUND_REFILLS.load(Ordering::Relaxed);
    let trap = notes.trap.as_deref();
    let unexplained = trap.unwrap_or("exit() with no recorded reason");
    let (is_normal, reason) = match &notes.exit {
        Some((status, reason)) => (*status == EXIT_QUIT, reason.as_str()),
        None => (false, unexplained),
    };
    let mut line = format!("ristar: exit: {reason}");
    let recording = recording();
    if let Some(recording) = recording.filter(|_| !is_normal) {
        let _ = write!(
            line,
            "; inputs recorded in {}",
            recording.movie_path.display()
        );
    }
    if let Some(report) = &notes.trap_report {
        let _ = write!(line, "; report in {}", report.display());
    }
    if let Some(recording) = recording {
        let frames = FRAMES.load(Ordering::Relaxed);
        append(
            &recording.movie,
            &format!("# exit: {reason}\n# frames: {frames}\n"),
        );
        if let Some((file, path)) = &recording.sound {
            append(
                file,
                &format!("{}\n# exit: {reason}\n", notes.times.totals(refills)),
            );
            if refills > 0 {
                let plural = if refills == 1 { "" } else { "s" };
                let _ = write!(
                    line,
                    "; {refills} audio refill{plural}, see {}",
                    path.display()
                );
            }
        }
    }
    IS_CLOSED.store(true, Ordering::Relaxed);
    eprintln!("{line}");
}
