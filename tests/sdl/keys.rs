//! Events as the desktop would send them.

use std::mem;

use sdl2_sys::{
    SDL_Event, SDL_EventType, SDL_KeyCode, SDL_Keymod, SDL_PushEvent, SDL_Scancode,
    SDL_WindowEventID,
};

use crate::cases::stop;

pub struct Key(pub SDL_KeyCode, pub SDL_Scancode);

pub const UP: Key = Key(SDL_KeyCode::SDLK_UP, SDL_Scancode::SDL_SCANCODE_UP);
pub const DOWN: Key = Key(SDL_KeyCode::SDLK_DOWN, SDL_Scancode::SDL_SCANCODE_DOWN);
pub const LEFT: Key = Key(SDL_KeyCode::SDLK_LEFT, SDL_Scancode::SDL_SCANCODE_LEFT);
pub const RIGHT: Key = Key(SDL_KeyCode::SDLK_RIGHT, SDL_Scancode::SDL_SCANCODE_RIGHT);
pub const A: Key = Key(SDL_KeyCode::SDLK_a, SDL_Scancode::SDL_SCANCODE_A);
pub const Z: Key = Key(SDL_KeyCode::SDLK_z, SDL_Scancode::SDL_SCANCODE_Z);
pub const S: Key = Key(SDL_KeyCode::SDLK_s, SDL_Scancode::SDL_SCANCODE_S);
pub const X: Key = Key(SDL_KeyCode::SDLK_x, SDL_Scancode::SDL_SCANCODE_X);
pub const D: Key = Key(SDL_KeyCode::SDLK_d, SDL_Scancode::SDL_SCANCODE_D);
pub const C: Key = Key(SDL_KeyCode::SDLK_c, SDL_Scancode::SDL_SCANCODE_C);
pub const RETURN: Key = Key(SDL_KeyCode::SDLK_RETURN, SDL_Scancode::SDL_SCANCODE_RETURN);
pub const Q: Key = Key(SDL_KeyCode::SDLK_q, SDL_Scancode::SDL_SCANCODE_Q);
pub const ESCAPE: Key = Key(SDL_KeyCode::SDLK_ESCAPE, SDL_Scancode::SDL_SCANCODE_ESCAPE);
pub const F11: Key = Key(SDL_KeyCode::SDLK_F11, SDL_Scancode::SDL_SCANCODE_F11);
pub const LEFT_CONTROL: SDL_Keymod = SDL_Keymod::KMOD_LCTRL;
pub const LEFT_ALT: SDL_Keymod = SDL_Keymod::KMOD_LALT;

fn push(kind: SDL_EventType, fill: impl FnOnce(&mut SDL_Event)) {
    // SAFETY: an event is plain numbers, for which zero is valid.
    let mut event: SDL_Event = unsafe { mem::zeroed() };
    event.type_ = kind as u32;
    fill(&mut event);
    // SAFETY: SDL copies the event.
    if unsafe { SDL_PushEvent(&raw mut event) } < 0 {
        stop("SDL_PushEvent rejected an event");
    }
}

fn push_key(kind: SDL_EventType, Key(code, place): &Key, modifiers: SDL_Keymod) {
    push(kind, |event| {
        event.key.state = u8::from(kind == SDL_EventType::SDL_KEYDOWN);
        event.key.keysym.sym = *code as i32;
        event.key.keysym.scancode = *place;
        event.key.keysym.mod_ = modifiers.0 as u16;
    });
}

impl Key {
    pub fn press_with(&self, modifiers: SDL_Keymod) {
        push_key(SDL_EventType::SDL_KEYDOWN, self, modifiers);
    }

    pub fn press(&self) {
        self.press_with(SDL_Keymod::KMOD_NONE);
    }

    pub fn release(&self) {
        push_key(SDL_EventType::SDL_KEYUP, self, SDL_Keymod::KMOD_NONE);
    }
}

fn push_window_event(what: SDL_WindowEventID) {
    push(SDL_EventType::SDL_WINDOWEVENT, |event| {
        event.window.event = what as u8;
    });
}

pub fn lose_focus() {
    push_window_event(SDL_WindowEventID::SDL_WINDOWEVENT_FOCUS_LOST);
}

pub fn close_window() {
    push_window_event(SDL_WindowEventID::SDL_WINDOWEVENT_CLOSE);
}

pub fn ask_to_quit() {
    push(SDL_EventType::SDL_QUIT, |_| {});
}
