//! Types the movie SDL_INPUT_MOVIE as key events, and quits at frame 40 in the way SDL_INPUT_QUIT names.

use std::cell::RefCell;
use std::{env, fs};

use crate::cases::stop;
use crate::keys::{self, Key};
use crate::machine;

const QUIT_FRAME: u32 = 40;

const KEYS: [(char, Key); 8] = [
    ('U', keys::UP),
    ('D', keys::DOWN),
    ('L', keys::LEFT),
    ('R', keys::RIGHT),
    ('A', keys::A),
    ('B', keys::S),
    ('C', keys::D),
    ('S', keys::RETURN),
];

struct Typist {
    changes: Vec<(u32, String)>,
    quit: Option<String>,
    held: String,
}

thread_local! {
    static TYPIST: RefCell<Typist> = RefCell::new(Typist::from_environment());
}

/// A game frame reads the events once, at its start, so those for the next one are sent at the end of this one.
pub fn type_next_frame() {
    TYPIST.with_borrow_mut(|typist| typist.start_frame(machine::frame() + 1));
}

fn movie(path: &str) -> Vec<(u32, String)> {
    let Ok(movie) = fs::read_to_string(path) else {
        stop(&format!("cannot read {path}"));
    };
    let change = |line: &str| {
        let (frame, buttons) = line.split_once(' ')?;
        Some((frame.parse().ok()?, buttons.trim().to_string()))
    };
    let changes: Vec<_> = movie.lines().filter_map(change).collect();
    match changes.first() {
        Some((0, buttons)) if buttons == "." => changes,
        _ => stop("the first frame of a typed movie must press nothing"),
    }
}

impl Typist {
    fn from_environment() -> Self {
        Self {
            changes: env::var("SDL_INPUT_MOVIE").map_or_else(|_| Vec::new(), |path| movie(&path)),
            quit: env::var("SDL_INPUT_QUIT").ok(),
            held: String::new(),
        }
    }

    fn start_frame(&mut self, frame: u32) {
        if let Some((_, wanted)) = self.changes.iter().find(|(start, _)| *start == frame) {
            for (button, key) in &KEYS {
                match (self.held.contains(*button), wanted.contains(*button)) {
                    (false, true) => key.press(),
                    (true, false) => key.release(),
                    (false, false) | (true, true) => {}
                }
            }
            self.held.clone_from(wanted);
        }
        if frame == QUIT_FRAME
            && let Some(quit) = &self.quit
        {
            match quit.as_str() {
                "escape" => {
                    keys::ESCAPE.press();
                    keys::ESCAPE.release();
                }
                "ctrlq" => keys::Q.press_with(keys::LEFT_CONTROL),
                "close" => keys::close_window(),
                "quit" => keys::ask_to_quit(),
                _ => stop("SDL_INPUT_QUIT names no way to quit"),
            }
        }
    }
}
