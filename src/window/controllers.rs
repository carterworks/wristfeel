//! Which of the plugged-in controllers is player 1's, and what it is pressing.

use sdl2_sys::{SDL_GameControllerAxis as Axis, SDL_GameControllerButton as Button};

use crate::buttons;
use crate::sdl::{self, Controller};
use crate::window::tell;

const STICK_THRESHOLD: i16 = 13107;
const NO_NAME: &str = "(no name)";

const BINDINGS: [(Button, u32); 8] = [
    (Button::SDL_CONTROLLER_BUTTON_DPAD_UP, buttons::UP),
    (Button::SDL_CONTROLLER_BUTTON_DPAD_DOWN, buttons::DOWN),
    (Button::SDL_CONTROLLER_BUTTON_DPAD_LEFT, buttons::LEFT),
    (Button::SDL_CONTROLLER_BUTTON_DPAD_RIGHT, buttons::RIGHT),
    (Button::SDL_CONTROLLER_BUTTON_X, buttons::A),
    (Button::SDL_CONTROLLER_BUTTON_A, buttons::B),
    (Button::SDL_CONTROLLER_BUTTON_B, buttons::C),
    (Button::SDL_CONTROLLER_BUTTON_START, buttons::START),
];
/// In Steam's desktop layout Y opens Steam's keyboard, so a button without a binding counts as use too.
const UNBOUND: [Button; 13] = [
    Button::SDL_CONTROLLER_BUTTON_Y,
    Button::SDL_CONTROLLER_BUTTON_BACK,
    Button::SDL_CONTROLLER_BUTTON_GUIDE,
    Button::SDL_CONTROLLER_BUTTON_LEFTSTICK,
    Button::SDL_CONTROLLER_BUTTON_RIGHTSTICK,
    Button::SDL_CONTROLLER_BUTTON_LEFTSHOULDER,
    Button::SDL_CONTROLLER_BUTTON_RIGHTSHOULDER,
    Button::SDL_CONTROLLER_BUTTON_MISC1,
    Button::SDL_CONTROLLER_BUTTON_PADDLE1,
    Button::SDL_CONTROLLER_BUTTON_PADDLE2,
    Button::SDL_CONTROLLER_BUTTON_PADDLE3,
    Button::SDL_CONTROLLER_BUTTON_PADDLE4,
    Button::SDL_CONTROLLER_BUTTON_TOUCHPAD,
];

/// The names SDL gives Valve's own controllers. Steam's virtual one ("Steam Virtual Gamepad") is left out
/// on purpose: SDL sees it only while Steam applies a game configuration, which is the remedy, not the
/// problem.
const STEAM_NAMES: [&str; 2] = ["Steam Controller", "Steam Deck"];

pub struct Controllers {
    chosen: Option<Controller>,
    report: String,
    is_steam_explained: bool,
}

impl Controllers {
    pub const NONE: Self = Self {
        chosen: None,
        report: String::new(),
        is_steam_explained: false,
    };

    pub fn take(&mut self) -> Option<Controller> {
        self.chosen.take()
    }

    pub fn choose(&mut self) {
        if self.chosen.as_ref().is_some_and(Controller::is_attached) {
            return;
        }
        if let Some(unplugged) = self.chosen.take() {
            unplugged.close();
        }
        self.chosen = sdl::joysticks()
            .filter(|joystick| sdl::is_controller(*joystick))
            .find_map(Controller::open);
    }

    /// Keyboards and mice can show up as joysticks without a mapping (a wireless keyboard's
    /// system-control interface does), so such a joystick is only mentioned, never called the controller.
    fn description(&self) -> String {
        let (mapped, unmapped): (Vec<i32>, Vec<i32>) =
            sdl::joysticks().partition(|joystick| sdl::is_controller(*joystick));
        if let Some(chosen) = &self.chosen {
            let name = chosen.name().unwrap_or_else(|| NO_NAME.to_string());
            let id = chosen.id();
            let others = mapped
                .iter()
                .filter(|joystick| sdl::joystick_id(**joystick) != id)
                .count();
            let player = format!("controller: {name} (GameController mapping) is player 1");
            return match others {
                0 => player,
                _ => format!("{player}; {others} more not used"),
            };
        }
        let none = "no controller seen by SDL (keyboard only)";
        let Some(first) = unmapped.first() else {
            return none.to_string();
        };
        format!(
            "{none}; {} joystick(s) without a GameController mapping not used, first: {} \
             (SDL_GAMECONTROLLERCONFIG can map one)",
            unmapped.len(),
            sdl::joystick_name(*first).unwrap_or_else(|| NO_NAME.to_string())
        )
    }

    /// SDL also announces every device present at start-up, so only a change is reported.
    pub fn report(&mut self, prefix: &str) {
        let description = self.description();
        if description == self.report {
            return;
        }
        tell(&format!("{prefix}{description}"));
        self.report = description;
        self.explain_steam();
    }

    fn explain_steam(&mut self) {
        let name = self.chosen.as_ref().and_then(Controller::name);
        let Some(name) = name.filter(|_| !self.is_steam_explained) else {
            return;
        };
        if STEAM_NAMES.iter().any(|steam| name.starts_with(steam)) {
            self.is_steam_explained = true;
            tell(&format!(
                "{name}: while Steam runs, its desktop layout may also type keys and open Steam's \
                 keyboard; adding ./play to Steam as a non-Steam game stops that"
            ));
        }
    }

    pub fn buttons(&self) -> u32 {
        let Some(controller) = &self.chosen else {
            return 0;
        };
        let pressed = BINDINGS
            .iter()
            .filter(|(button, _)| controller.is_pressed(*button))
            .fold(0, |pressed, (_, button)| pressed | button);
        let x = controller.stick(Axis::SDL_CONTROLLER_AXIS_LEFTX);
        let y = controller.stick(Axis::SDL_CONTROLLER_AXIS_LEFTY);
        pressed
            | direction(x, buttons::LEFT, buttons::RIGHT)
            | direction(y, buttons::UP, buttons::DOWN)
    }

    pub fn is_used(&self) -> bool {
        let Some(controller) = &self.chosen else {
            return false;
        };
        let sticks = [
            Axis::SDL_CONTROLLER_AXIS_LEFTX,
            Axis::SDL_CONTROLLER_AXIS_LEFTY,
            Axis::SDL_CONTROLLER_AXIS_RIGHTX,
            Axis::SDL_CONTROLLER_AXIS_RIGHTY,
        ];
        let bound = BINDINGS.iter().map(|(button, _)| button);
        bound
            .chain(&UNBOUND)
            .any(|button| controller.is_pressed(*button))
            || sticks
                .into_iter()
                .any(|stick| direction(controller.stick(stick), 1, 1) != 0)
    }
}

const fn direction(stick: i16, negative: u32, positive: u32) -> u32 {
    if stick <= -STICK_THRESHOLD {
        negative
    } else if stick >= STICK_THRESHOLD {
        positive
    } else {
        0
    }
}
