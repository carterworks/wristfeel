//! The window, with everything the player sees, hears and presses.

use std::env;
use std::ffi::CStr;
use std::io::{self, Write};
use std::mem;
use std::time::Instant;

use sdl2_sys::SDL_KeyCode;

use crate::controllers::Controllers;
use crate::keyboard::Keyboard;
use crate::pacing::Pace;
use crate::sdl::{self, Event, Key, Picture, Screen};
use crate::sound::Sound;

const DISPLAY_VARIABLES: [&str; 3] = ["DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR"];

/// In one write, so that another program's lines cannot split it. The game goes on without its error output.
pub fn tell(line: &str) {
    let _ = io::stderr().write_all(format!("ristar: {line}\n").as_bytes());
}

fn report_no_video(function: &str) {
    tell(&format!(
        "cannot open a window: {function} failed: {}",
        sdl::error()
    ));
    let checked = DISPLAY_VARIABLES.map(|name| {
        let value = env::var_os(name).filter(|value| !value.is_empty());
        let value = value.map_or("(unset)".to_string(), |value| {
            value.to_string_lossy().into_owned()
        });
        format!(" {name}={value}")
    });
    tell(&format!("checked{}", checked.concat()));
    tell("start the game with ./play, which finds the display for you");
}

fn report_start_failure(function: &str) {
    let line = format!("plat_init: {function} failed: {}\n", sdl::error());
    let _ = io::stderr().write_all(line.as_bytes());
}

fn milliseconds_since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// What happened since the last frame, for the session's audio log. Must match `struct plat_frame_notes` in run.h.
#[repr(C)]
#[derive(Default)]
pub struct Notes {
    pub audio_refills: u32,
    pub audio_dropped: u32,
    pub queued_before: u32,
    pub queued_after: u32,
    events: u32,
    events_ms: f64,
    present_ms: f64,
}

pub struct Window {
    screen: Option<Screen>,
    sound: Sound,
    keyboard: Keyboard,
    controllers: Controllers,
    pace: Option<Pace>,
    pub quit_reason: Option<&'static CStr>,
    pub keeps_keyboard: bool,
    is_keyboard_ignored: bool,
    pub can_probe_audio: bool,
    notes: Notes,
}

impl Window {
    pub const CLOSED: Self = Self {
        screen: None,
        sound: Sound::OFF,
        keyboard: Keyboard::RELEASED,
        controllers: Controllers::NONE,
        pace: None,
        quit_reason: None,
        keeps_keyboard: false,
        is_keyboard_ignored: false,
        can_probe_audio: false,
        notes: Notes {
            audio_refills: 0,
            audio_dropped: 0,
            queued_before: 0,
            queued_after: 0,
            events: 0,
            events_ms: 0.0,
            present_ms: 0.0,
        },
    };

    pub fn open(&mut self, title: &CStr, scale: i32) -> bool {
        sdl::leave_signals_alone();
        if sdl::start(sdl::CONTROLLERS_AND_TIMER).is_err() {
            report_start_failure("SDL_Init");
            return false;
        }
        if sdl::start(sdl::VIDEO).is_err() {
            report_no_video("SDL video");
            return false;
        }
        let screen = match Screen::open(title, scale.max(1)) {
            Ok(screen) => screen,
            Err(function @ "SDL_CreateWindow") => {
                report_no_video(function);
                return false;
            }
            Err(function) => {
                report_start_failure(function);
                return false;
            }
        };
        *self = Self {
            screen: Some(screen),
            sound: Sound::open(self.can_probe_audio),
            keeps_keyboard: self.keeps_keyboard,
            can_probe_audio: self.can_probe_audio,
            ..Self::CLOSED
        };
        self.controllers.choose();
        self.controllers.report("");
        true
    }

    pub fn close(&mut self) {
        sdl::stop(
            self.controllers.take(),
            self.sound.speaker.take(),
            self.screen.take(),
        );
        self.pace = None;
    }

    pub fn show(&mut self, picture: &Picture, width: i32, height: i32) {
        let Some(screen) = self.screen.as_ref().filter(|_| width > 0 && height > 0) else {
            return;
        };
        let start = Instant::now();
        screen.show(picture, width, height);
        self.notes.present_ms += milliseconds_since(start);
    }

    fn request_quit(&mut self, reason: &'static CStr) {
        self.quit_reason.get_or_insert(reason);
    }

    fn press(&mut self, key: &Key) {
        if key.is_repeat {
            return;
        }
        let is_return = key.is(SDL_KeyCode::SDLK_RETURN);
        if key.is(SDL_KeyCode::SDLK_q) && key.has_control() {
            self.request_quit(c"Ctrl+Q");
        } else if key.is(SDL_KeyCode::SDLK_F11) || is_return && key.has_alt() {
            if let Some(screen) = &self.screen {
                screen.toggle_fullscreen();
            }
        } else if !self.is_keyboard_ignored {
            self.keyboard.note(key, true);
        }
    }

    fn handle(&mut self, event: &Event) {
        match event {
            Event::Quit => self.request_quit(c"the desktop asked the game to quit (SDL_QUIT)"),
            Event::WindowClosed => self.request_quit(c"window closed"),
            Event::FocusLost => self.keyboard = Keyboard::RELEASED,
            Event::ControllersChanged => {
                self.controllers.choose();
                self.controllers.report("hot-plug: ");
            }
            Event::KeyDown(key) => self.press(key),
            Event::KeyUp(key) => self.keyboard.note(key, false),
            Event::Other => {}
        }
    }

    pub fn handle_events(&mut self) {
        let start = Instant::now();
        while let Some(event) = sdl::next_event() {
            self.notes.events += 1;
            self.handle(&event);
        }
        self.notes.events_ms += milliseconds_since(start);
    }

    /// Steam's desktop layout types keys for the same presses that the controller reports (A types Return,
    /// which is Start), so once the controller has been used the keyboard's game keys would only double or
    /// corrupt its input.
    pub fn buttons(&mut self) -> u32 {
        if !self.keeps_keyboard && !self.is_keyboard_ignored && self.controllers.is_used() {
            self.is_keyboard_ignored = true;
            tell("controller in use, keyboard game keys ignored (--keyboard-too to keep both)");
        }
        let from_keyboard = if self.is_keyboard_ignored {
            0
        } else {
            self.keyboard.buttons
        };
        from_keyboard | self.controllers.buttons()
    }

    pub fn play(&mut self, sound: &[[i16; 2]]) {
        self.sound.submit(sound, &mut self.notes);
    }

    pub fn take_notes(&mut self) -> Notes {
        mem::take(&mut self.notes)
    }

    pub fn end_frame(&mut self) {
        let pace = self
            .pace
            .get_or_insert_with(|| Pace::starting(sdl::ticks(), sdl::ticks_per_second()));
        pace.end_frame(sdl::ticks(), self.sound.queued_frames());
        while let Some(milliseconds) = pace.milliseconds_left(sdl::ticks()) {
            sdl::sleep(milliseconds);
        }
    }
}
