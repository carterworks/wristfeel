//! What a developer needs to find the code that the translation lacks. `ristar-dev trap-to-db` reads it.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

use crate::abi::{self, FRAMES_DONE};
use crate::game;
use crate::jumps;
use crate::m68k::Cpu;
use crate::{session, signals};

const STACK_LONGS: u32 = 8;
const SCENE_ID: u32 = 0xFF_E57D;
const SCENE_ACT: u32 = 0xFF_E5A2;
const SCENE_LOADED_ID: u32 = 0xFF_E5BE;

/// Where the run's inputs came from and where its log goes.
pub struct Origin {
    pub movie: Option<PathBuf>,
    pub out: Option<PathBuf>,
}

static ORIGIN: OnceLock<Origin> = OnceLock::new();

pub fn begin(origin: Origin) {
    ORIGIN.get_or_init(|| origin);
}

fn path() -> PathBuf {
    if let Some(movie) = session::movie_path() {
        return movie.with_extension("trap");
    }
    if let Some(out) = ORIGIN.get().and_then(|origin| origin.out.as_ref()) {
        let mut name = out.components().collect::<PathBuf>().into_os_string();
        name.push(".trap");
        return name.into();
    }
    let directory = session::program_directory().join("traps");
    let _ = fs::create_dir(&directory);
    session::keep_newest(&directory, ".trap");
    let stamp = session::stamp(&signals::local_time());
    directory.join(format!("{stamp}.trap"))
}

pub fn write(cpu: &Cpu, line: &str) {
    let path = path();
    let shown = path.display().to_string();
    if let Err(problem) = fs::write(&path, text(cpu, line)) {
        eprintln!("ristar: no trap report: cannot write {shown}: {problem}");
    } else if !session::note_trap_report(path) {
        eprintln!("ristar: trap report written to {shown}");
    }
}

fn text(cpu: &Cpu, line: &str) -> String {
    let (site, target, kind) = if line.starts_with("UNKNOWN TARGET ") {
        let target = format!("{:06X}", cpu.target());
        (
            cpu.jump_from.get(),
            target,
            char::from(cpu.jump_kind.get()).to_string(),
        )
    } else {
        (cpu.instruction.get(), "none".into(), "none".into())
    };
    let program =
        std::env::current_exe().map_or("unknown".into(), |path| path.display().to_string());
    format!(
        "# ristar trap report\n\
         trap: {line}\n\
         site: {:06X}\n\
         target: {target}\n\
         kind: {kind}\n\
         frame: {}\n\
         {}\
         binary: {program}\n\
         functions: {}\n\
         {}\
         {}\
         {}",
        site & 0xFF_FFFF,
        FRAMES_DONE.load(Ordering::Relaxed),
        movie_lines(),
        game::function_count(),
        scene_line(),
        cpu_lines(cpu),
        transfer_lines(),
    )
}

fn movie_lines() -> String {
    let replayed = ORIGIN.get().and_then(|origin| origin.movie.as_deref());
    let (movie, kind) = match (session::movie_path(), replayed) {
        (Some(movie), _) => (absolute(movie), "inputs recorded by this run"),
        (None, Some(movie)) => (absolute(movie), "the --movie this run replayed"),
        (None, None) => ("none".into(), "none (no movie and no session)"),
    };
    format!("session: {movie}\nmovie kind: {kind}\n")
}

fn absolute(path: &Path) -> String {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.into());
    path.display().to_string()
}

fn ram_long(address: u32) -> u32 {
    abi::with_ram(|ram| {
        let byte = |offset| ram[(address.wrapping_add(offset) & 0xFFFF) as usize];
        u32::from_be_bytes([byte(0), byte(1), byte(2), byte(3)])
    })
}

fn scene_line() -> String {
    let byte = |address: u32| ram_long(address) >> 24;
    format!(
        "scene: scene_id {SCENE_ID:06X}={:02X} scene_act {SCENE_ACT:06X}={:02X} \
         scene_loaded_id {SCENE_LOADED_ID:06X}={:02X}\n",
        byte(SCENE_ID),
        byte(SCENE_ACT),
        byte(SCENE_LOADED_ID),
    )
}

fn cpu_lines(cpu: &Cpu) -> String {
    let (pc, status) = (cpu.target(), cpu.status());
    let mut lines = format!("registers:\n  pc {pc:06X}  sr {status:04X}\n");
    for (letter, registers) in [('d', &cpu.d), ('a', &cpu.a)] {
        lines.push(' ');
        for (number, register) in registers.iter().enumerate() {
            let _ = write!(lines, " {letter}{number} {:08X}", register.get());
        }
        lines.push('\n');
    }
    let stack = cpu.a[7].get();
    if stack & 0xFF_FFFF >= 0xE0_0000 {
        let _ = write!(
            lines,
            "stack ({STACK_LONGS} longwords from a7, raw: return addresses are among them):\n "
        );
        for place in 0..STACK_LONGS {
            let address = stack.wrapping_add(4 * place);
            let _ = write!(
                lines,
                " {:06X}:{:08X}",
                address & 0xFF_FFFF,
                ram_long(address)
            );
        }
        lines.push('\n');
    }
    lines
}

fn transfer_lines() -> String {
    let (total, last) = jumps::last();
    let mut lines = format!(
        "transfers (the last {} indirect transfers through m68k_jump, oldest first; {total} in this run):\n",
        last.len()
    );
    for transfer in last {
        let kind = char::from(transfer.kind);
        let _ = writeln!(
            lines,
            "  {kind} {:06X} -> {:06X}",
            transfer.from, transfer.to
        );
    }
    lines
}
