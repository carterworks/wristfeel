//! Virtual joysticks, which SDL shows the game like real ones.

use std::ffi::{CStr, c_int};
use std::mem;

use sdl2_sys as sys;
use sdl2_sys::{SDL_GameControllerAxis, SDL_GameControllerButton, SDL_JoystickType};

use crate::cases::stop;

const BUTTONS: u16 = SDL_GameControllerButton::SDL_CONTROLLER_BUTTON_MAX as u16;
const AXES: u16 = SDL_GameControllerAxis::SDL_CONTROLLER_AXIS_MAX as u16;

pub struct Pad {
    index: c_int,
    joystick: *mut sys::SDL_Joystick,
}

/// Before the game starts SDL, a test that plugs something in must do so.
pub fn start_joysticks() {
    // SAFETY: any part may be started at any time.
    if unsafe { sys::SDL_InitSubSystem(sys::SDL_INIT_JOYSTICK) } != 0 {
        stop("SDL cannot start its joysticks");
    }
}

pub fn stop_joysticks() {
    // SAFETY: any part may be stopped at any time.
    unsafe { sys::SDL_QuitSubSystem(sys::SDL_INIT_JOYSTICK) }
}

pub fn count() -> c_int {
    // SAFETY: it only counts.
    unsafe { sys::SDL_NumJoysticks() }
}

impl Pad {
    fn plug_in_kind(name: &CStr, fill: impl FnOnce(&mut sys::SDL_VirtualJoystickDesc)) -> Self {
        // SAFETY: the description is plain numbers, pointers and absent callbacks, for which zero is valid.
        let mut description: sys::SDL_VirtualJoystickDesc = unsafe { mem::zeroed() };
        description.version = sys::SDL_VIRTUAL_JOYSTICK_DESC_VERSION as u16;
        description.name = name.as_ptr();
        fill(&mut description);
        // SAFETY: SDL copies the description and checks the index.
        let (index, joystick) = unsafe {
            let index = sys::SDL_JoystickAttachVirtualEx(&raw const description);
            (index, sys::SDL_JoystickOpen(index))
        };
        if index < 0 || joystick.is_null() {
            stop(&format!("cannot plug in the virtual joystick {name:?}"));
        }
        Self { index, joystick }
    }

    pub fn plug_in(name: &CStr) -> Self {
        Self::plug_in_kind(name, |pad| {
            pad.type_ = SDL_JoystickType::SDL_JOYSTICK_TYPE_GAMECONTROLLER as u16;
            pad.nbuttons = BUTTONS;
            pad.naxes = AXES;
            pad.button_mask = (1 << BUTTONS) - 1;
            pad.axis_mask = (1 << AXES) - 1;
        })
    }

    pub fn plug_in_unmapped(name: &CStr) -> Self {
        Self::plug_in_kind(name, |stick| {
            stick.type_ = SDL_JoystickType::SDL_JOYSTICK_TYPE_UNKNOWN as u16;
            stick.nbuttons = 12;
            stick.naxes = 2;
            stick.nhats = 1;
        })
    }

    pub fn has_mapping(&self) -> bool {
        // SAFETY: SDL checks the index.
        unsafe { sys::SDL_IsGameController(self.index) == sys::SDL_bool::SDL_TRUE }
    }

    pub fn close(self) {
        // SAFETY: the joystick is open, and nothing uses it after this.
        unsafe { sys::SDL_JoystickClose(self.joystick) }
    }

    pub fn unplug(self) {
        // SAFETY: the joystick is open, and nothing uses it after its last line. SDL checks the indexes.
        let is_unplugged = unsafe {
            let id = sys::SDL_JoystickInstanceID(self.joystick);
            sys::SDL_JoystickClose(self.joystick);
            let mut indexes = 0..count();
            let index = indexes.find(|index| sys::SDL_JoystickGetDeviceInstanceID(*index) == id);
            index.is_some_and(|index| sys::SDL_JoystickDetachVirtual(index) == 0)
        };
        if !is_unplugged {
            stop("cannot unplug a virtual joystick");
        }
    }

    pub fn set_button(&self, button: c_int, is_down: bool) {
        // SAFETY: the joystick is open, and SDL checks the number.
        unsafe { sys::SDL_JoystickSetVirtualButton(self.joystick, button, is_down.into()) };
    }

    pub fn press(&self, button: SDL_GameControllerButton) {
        self.set_button(button as c_int, true);
    }

    pub fn release(&self, button: SDL_GameControllerButton) {
        self.set_button(button as c_int, false);
    }

    pub fn tilt(&self, axis: SDL_GameControllerAxis, place: i16) {
        // SAFETY: the joystick is open, and SDL checks the number.
        unsafe { sys::SDL_JoystickSetVirtualAxis(self.joystick, axis as c_int, place) };
    }

    pub fn push_hat_up(&self) {
        // SAFETY: the joystick is open, and SDL checks the number.
        unsafe { sys::SDL_JoystickSetVirtualHat(self.joystick, 0, sys::SDL_HAT_UP as u8) };
    }
}
