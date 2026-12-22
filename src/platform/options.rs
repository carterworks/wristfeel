//! The command line.

use std::ffi::OsString;
use std::path::PathBuf;

pub struct Options {
    pub rom: PathBuf,
    pub movie: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub wav: Option<PathBuf>,
    pub session_dir: Option<PathBuf>,
    pub frames: u32,
    pub frame_every: u32,
    pub scale: i32,
    pub keeps_keyboard: bool,
}

const USAGE: &str = "\
usage: ristar [options]
  --rom FILE          cartridge image (default rom/ristar.md)
  --movie FILE        input movie
  --out DIR           write per-frame hashes, frames and states
  --frames N          stop after N frames (0 = unlimited)
  --frame-every K     write every K-th frame as a PPM
  --scale N           window scale (default 3)
  --wav FILE          write the game's audio as a 48 kHz stereo WAV
";
const WINDOW_USAGE: &str = "  --session-dir DIR   record the session's inputs there (default: local/sessions/ in the repository)
  --keyboard-too      keep the keyboard's game keys after a controller is used
";

pub fn usage(is_interactive: bool) -> String {
    let more = if is_interactive { WINDOW_USAGE } else { "" };
    format!("{USAGE}{more}")
}

pub fn parse(
    arguments: impl IntoIterator<Item = OsString>,
    is_interactive: bool,
) -> Result<Options, String> {
    let mut options = Options {
        rom: "rom/ristar.md".into(),
        movie: None,
        out: None,
        wav: None,
        session_dir: None,
        frames: 0,
        frame_every: 0,
        scale: 3,
        keeps_keyboard: false,
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        let name = argument.to_string_lossy();
        if name == "--keyboard-too" {
            if !is_interactive {
                return Err(format!(
                    "{name} is for the binary with a window (build/ristar)"
                ));
            }
            options.keeps_keyboard = true;
            continue;
        }
        let mut value = || arguments.next().ok_or(format!("{name} needs a value"));
        match &*name {
            "--rom" => options.rom = value()?.into(),
            "--movie" => options.movie = Some(value()?.into()),
            "--out" => options.out = Some(value()?.into()),
            "--wav" => options.wav = Some(value()?.into()),
            "--session-dir" => options.session_dir = Some(value()?.into()),
            "--frames" => options.frames = number(&name, &value()?)?,
            "--frame-every" => options.frame_every = number(&name, &value()?)?,
            "--scale" => options.scale = number(&name, &value()?)?,
            _ => return Err(format!("unknown option {name}")),
        }
    }
    Ok(options)
}

fn number<T: std::str::FromStr>(name: &str, value: &OsString) -> Result<T, String> {
    let number = value.to_str().and_then(|value| value.parse().ok());
    number.ok_or_else(|| format!("{name} needs a number, not {}", value.display()))
}
