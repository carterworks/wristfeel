//! Opens the sound device in another process first. The open can stall for ever inside the sound library when
//! no sound server answers, and a stall in another process can be killed.

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, PipeReader, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::process::parent_id;
use std::process::{self, Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::os;
use crate::sdl;
use crate::sound;

const PROGRAM: &str = "/proc/self/exe";
const REQUEST: &str = "--internal-audio-probe";
const TIME_LIMIT: Duration = Duration::from_secs(3);
const TIME_TO_END: Duration = Duration::from_millis(100);
const LONGEST_ERROR: usize = 300;

const STARTED: &str = "probe";
const DRIVER: &str = "init ";
const NO_DRIVER: &str = "nodriver ";
const FAILED: &str = "fail ";
const OPENED: &str = "ok";

pub struct Failure {
    pub driver: Option<String>,
    pub reason: String,
}

/// Goes to the standard input, which is a pipe: sound libraries may print on the other two.
struct Answers(File);

fn input() -> io::Result<File> {
    Ok(File::from(io::stdin().as_fd().try_clone_to_owned()?))
}

/// The process that asks for a probe, if this one was started to be one.
fn asking_parent() -> Option<u32> {
    let arguments: Vec<String> = env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let [request, parent] = arguments.as_slice() else {
        return None;
    };
    let is_pipe = || Some(input().ok()?.metadata().ok()?.file_type().is_fifo());
    let parent = parent.parse().ok()?;
    (request == REQUEST && parent == parent_id() && is_pipe()?).then_some(parent)
}

impl Answers {
    fn send(&self, kind: &str, detail: &str) {
        let detail = detail.lines().next().unwrap_or_default();
        let detail: String = detail.chars().take(LONGEST_ERROR).collect();
        // A parent that is gone kills this process anyway.
        let _ = (&self.0).write_all(format!("{kind}{detail}\n").as_bytes());
    }
}

/// Every program with a window starts with this. It never returns in the process that `check` starts.
pub fn answer_if_requested() {
    let Some(parent) = asking_parent() else {
        return;
    };
    if os::belong_to_parent(parent)
        && let Ok(input) = input()
    {
        open_device(&Answers(input));
    }
    os::exit_at_once();
}

fn open_device(answers: &Answers) {
    answers.send(STARTED, "");
    sdl::leave_signals_alone();
    if let Err(error) = sdl::start(sdl::AUDIO) {
        answers.send(NO_DRIVER, &error);
        return;
    }
    answers.send(DRIVER, &sdl::audio_driver().unwrap_or_default());
    match sound::open_speaker() {
        Ok(_) => answers.send(OPENED, ""),
        Err(error) => answers.send(FAILED, &error),
    }
}

fn read_answers(pipe: PipeReader, answers: &Sender<String>) {
    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
        if answers.send(line).is_err() {
            return;
        }
    }
}

fn start() -> io::Result<(Child, Receiver<String>)> {
    let (reader, writer) = io::pipe()?;
    let child = Command::new(PROGRAM)
        .args([REQUEST, &process::id().to_string()])
        .stdin(writer)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let (sender, answers) = mpsc::channel();
    thread::spawn(move || read_answers(reader, &sender));
    Ok((child, answers))
}

/// Whether the process ended by itself before then, with an exit status.
fn has_exited_by(child: &mut Child, deadline: Instant) -> bool {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().is_some(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(1)),
            Ok(None) | Err(_) => return false,
        }
    }
}

fn has_exited(child: &mut Child) -> bool {
    has_exited_by(child, Instant::now() + TIME_TO_END)
}

fn kill(child: &mut Child) {
    // It fails only when the process has already ended.
    let _ = child.kill();
    has_exited(child);
}

/// Whether the sound device can be opened without a stall. Where no probe can run, the game opens the device
/// without one.
pub fn check() -> Result<(), Failure> {
    let deadline = Instant::now() + TIME_LIMIT;
    let Ok((mut child, answers)) = start() else {
        return Ok(());
    };
    let mut is_started = false;
    let mut driver = None;
    let reason = loop {
        let time_left = deadline.saturating_duration_since(Instant::now());
        match answers.recv_timeout(time_left) {
            Ok(line) => {
                if line == OPENED {
                    if !has_exited_by(&mut child, deadline) {
                        kill(&mut child);
                    }
                    return Ok(());
                } else if line == STARTED {
                    is_started = true;
                } else if let Some(name) = line.strip_prefix(DRIVER) {
                    driver = Some(name.to_string());
                } else if let Some(error) = [NO_DRIVER, FAILED]
                    .iter()
                    .find_map(|kind| line.strip_prefix(kind))
                {
                    has_exited(&mut child);
                    break error.to_string();
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                kill(&mut child);
                let step = match driver {
                    Some(_) => "opening the audio device",
                    None => "starting the audio driver",
                };
                let seconds = TIME_LIMIT.as_secs();
                break format!("{step} did not return in time ({seconds} s)");
            }
            Err(RecvTimeoutError::Disconnected) => {
                if !is_started && has_exited(&mut child) {
                    return Ok(());
                }
                break "the audio probe ended without an answer".to_string();
            }
        }
    };
    Err(Failure { driver, reason })
}
