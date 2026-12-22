//! The keys that stand for the buttons of player 1's controller.

use sdl2_sys::SDL_KeyCode;

use crate::buttons;
use crate::sdl::{self, Key};

const BINDINGS: [(SDL_KeyCode, u32); 11] = [
    (SDL_KeyCode::SDLK_UP, buttons::UP),
    (SDL_KeyCode::SDLK_DOWN, buttons::DOWN),
    (SDL_KeyCode::SDLK_LEFT, buttons::LEFT),
    (SDL_KeyCode::SDLK_RIGHT, buttons::RIGHT),
    (SDL_KeyCode::SDLK_a, buttons::A),
    (SDL_KeyCode::SDLK_z, buttons::A),
    (SDL_KeyCode::SDLK_s, buttons::B),
    (SDL_KeyCode::SDLK_x, buttons::B),
    (SDL_KeyCode::SDLK_d, buttons::C),
    (SDL_KeyCode::SDLK_c, buttons::C),
    (SDL_KeyCode::SDLK_RETURN, buttons::START),
];

/// Remembers keys by their place, so that a change of layout cannot leave one held.
pub struct Keyboard {
    is_down: [bool; sdl::KEY_PLACES],
    pub buttons: u32,
}

impl Keyboard {
    pub const RELEASED: Self = Self {
        is_down: [false; sdl::KEY_PLACES],
        buttons: 0,
    };

    pub fn note(&mut self, key: &Key, is_down: bool) {
        if !BINDINGS.iter().any(|(code, _)| key.is(*code)) {
            return;
        }
        if let Some(place) = self.is_down.get_mut(key.place) {
            *place = is_down;
        }
        self.buttons = BINDINGS
            .iter()
            .filter(|(code, _)| self.is_down[sdl::place_of(*code)])
            .fold(0, |held, (_, button)| held | button);
    }
}
