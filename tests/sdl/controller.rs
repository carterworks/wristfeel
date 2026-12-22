//! Which controller is player 1's as controllers come and go, what each of its buttons and sticks does, and when
//! it takes over from the keyboard. The lines that the game prints are read back from its error output.

use std::ffi::CStr;
use std::fs;
use std::sync::atomic::Ordering;

use sdl2_sys::{SDL_GameControllerAxis as Axis, SDL_GameControllerButton as Button};

use crate::FULLSCREEN_CHANGES;
use crate::cases::{Cases, stop};
use crate::keys::{self, Key};
use crate::machine::{self, IDLE, Port};
use crate::pads::{self, Pad};

const EDGE: i16 = 13107;
const START_BIT: u32 = 0x80;
const ONE: &CStr = c"Ristar Test Pad 1";
const TWO: &CStr = c"Ristar Test Pad 2";
const UP_LEFT: Port = Port(0x3A, 0x32);
const UP_RIGHT: Port = Port(0x36, 0x32);
const RIGHT_B: Port = Port(0x27, 0x33);

const BUTTONS: [(&str, Button, Port); 13] = [
    (
        "dpad-up-is-UP",
        Button::SDL_CONTROLLER_BUTTON_DPAD_UP,
        machine::UP,
    ),
    (
        "dpad-down-is-DOWN",
        Button::SDL_CONTROLLER_BUTTON_DPAD_DOWN,
        machine::DOWN,
    ),
    (
        "dpad-left-is-LEFT",
        Button::SDL_CONTROLLER_BUTTON_DPAD_LEFT,
        machine::LEFT,
    ),
    (
        "dpad-right-is-RIGHT",
        Button::SDL_CONTROLLER_BUTTON_DPAD_RIGHT,
        machine::RIGHT,
    ),
    ("X-is-A", Button::SDL_CONTROLLER_BUTTON_X, machine::A),
    ("A-is-B", Button::SDL_CONTROLLER_BUTTON_A, machine::B),
    ("B-is-C", Button::SDL_CONTROLLER_BUTTON_B, machine::C),
    (
        "Start-is-START",
        Button::SDL_CONTROLLER_BUTTON_START,
        machine::START,
    ),
    ("Y-is-nothing", Button::SDL_CONTROLLER_BUTTON_Y, IDLE),
    ("Back-is-nothing", Button::SDL_CONTROLLER_BUTTON_BACK, IDLE),
    (
        "Guide-is-nothing",
        Button::SDL_CONTROLLER_BUTTON_GUIDE,
        IDLE,
    ),
    (
        "LeftShoulder-is-nothing",
        Button::SDL_CONTROLLER_BUTTON_LEFTSHOULDER,
        IDLE,
    ),
    (
        "RightShoulder-is-nothing",
        Button::SDL_CONTROLLER_BUTTON_RIGHTSHOULDER,
        IDLE,
    ),
];

const STICKS: [(&str, Axis, i16, Port); 12] = [
    (
        "left-x",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        i16::MIN,
        machine::LEFT,
    ),
    (
        "left-x",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        i16::MAX,
        machine::RIGHT,
    ),
    (
        "left-y",
        Axis::SDL_CONTROLLER_AXIS_LEFTY,
        i16::MIN,
        machine::UP,
    ),
    (
        "left-y",
        Axis::SDL_CONTROLLER_AXIS_LEFTY,
        i16::MAX,
        machine::DOWN,
    ),
    (
        "left-x in dead zone",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        1 - EDGE,
        IDLE,
    ),
    (
        "left-x in dead zone",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        EDGE - 1,
        IDLE,
    ),
    (
        "left-y in dead zone",
        Axis::SDL_CONTROLLER_AXIS_LEFTY,
        1 - EDGE,
        IDLE,
    ),
    (
        "left-y in dead zone",
        Axis::SDL_CONTROLLER_AXIS_LEFTY,
        EDGE - 1,
        IDLE,
    ),
    (
        "left-x at edge",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        -EDGE,
        machine::LEFT,
    ),
    (
        "left-x at edge",
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        EDGE,
        machine::RIGHT,
    ),
    (
        "right-x, not mapped",
        Axis::SDL_CONTROLLER_AXIS_RIGHTX,
        i16::MIN,
        IDLE,
    ),
    (
        "right-y, not mapped",
        Axis::SDL_CONTROLLER_AXIS_RIGHTY,
        i16::MAX,
        IDLE,
    ),
];

const GAME_KEYS: [Key; 11] = [
    keys::UP,
    keys::DOWN,
    keys::LEFT,
    keys::RIGHT,
    keys::A,
    keys::Z,
    keys::S,
    keys::X,
    keys::D,
    keys::C,
    keys::RETURN,
];

const NO_CONTROLLER: &str = "no controller seen by SDL (keyboard only)";
const SWITCHED: &str =
    "ristar: controller in use, keyboard game keys ignored (--keyboard-too to keep both)\n";
const STEAM_ADVICE: &str = ": while Steam runs, its desktop layout may also type keys and open \
    Steam's keyboard; adding ./play to Steam as a non-Steam game stops that\n";

/// The game reads its input once a frame, and SDL can take one more to report a change.
fn settle() {
    machine::run_frames(2);
}

struct Session<'a> {
    cases: Cases,
    error_log: &'a str,
    read: usize,
}

impl Session<'_> {
    fn new_lines(&mut self) -> String {
        let Ok(log) = fs::read_to_string(self.error_log) else {
            stop(&format!("cannot read {}", self.error_log));
        };
        let new = log.get(self.read..).unwrap_or_default().to_string();
        self.read = log.len();
        new
    }

    fn check_port(&mut self, name: &str, wanted: Port) {
        let port = machine::port_a();
        let details = format!("port A {port:X?}, expected {wanted:X?}");
        self.cases.check(name, port == wanted, &details);
    }

    /// The line must be printed once since the last look, whatever else is.
    fn check_line(&mut self, name: &str, line: &str) {
        let lines = self.new_lines();
        let is_printed_once = lines.matches(line).count() == 1;
        self.cases.check(name, is_printed_once, &lines);
    }

    fn check_player(&mut self, name: &str, prefix: &str, description: &str) {
        self.check_line(name, &format!("ristar: {prefix}{description}\n"));
    }

    fn check_no_line(&mut self, name: &str, text: &str) {
        let lines = self.new_lines();
        self.cases.check(name, !lines.contains(text), &lines);
    }

    fn check_press(&mut self, name: &str, pad: &Pad, button: Button, wanted: Port) {
        pad.press(button);
        settle();
        let pressed = machine::port_a();
        pad.release(button);
        settle();
        let released = machine::port_a();
        self.cases.check(
            name,
            pressed == wanted && released == IDLE,
            &format!("{pressed:X?}, then {released:X?}"),
        );
    }

    fn check_second_is_ignored(&mut self, name: &str, second: &Pad, button: Button) {
        second.press(button);
        settle();
        self.cases.check(
            name,
            machine::port_a() == IDLE && machine::port_b() == IDLE,
            "neither port reads the second controller",
        );
        second.release(button);
        settle();
    }

    fn check_key(&mut self, name: &str, key: &Key, wanted: Port) {
        key.press();
        settle();
        self.check_port(name, wanted);
        key.release();
        settle();
    }
}

fn open(title: &CStr) {
    machine::open(title);
    settle();
}

fn player_1(name: &CStr) -> String {
    let name = name.to_string_lossy();
    format!("controller: {name} (GameController mapping) is player 1")
}

fn two_at_start(session: &mut Session) {
    pads::start_joysticks();
    let (one, two) = (Pad::plug_in(ONE), Pad::plug_in(TWO));
    open(c"controller-two-at-start");
    let line = format!("{}; 1 more not used", player_1(ONE));
    session.check_player("start-two-pads-line", "", &line);
    let button = Button::SDL_CONTROLLER_BUTTON_A;
    session.check_second_is_ignored("start-two-pads-second-ignored", &two, button);
    session.check_press("start-two-pads-first-is-player-1", &one, button, machine::B);
    one.close();
    two.close();
    machine::close();
    pads::stop_joysticks();
}

fn joystick_only(session: &mut Session) {
    pads::start_joysticks();
    let stick = Pad::plug_in_unmapped(c"Ristar Test Stick");
    let has_mapping = stick.has_mapping();
    session
        .cases
        .check("joystick-only-has-no-mapping", !has_mapping, "");
    open(c"controller-joystick-only");
    let line = format!(
        "{NO_CONTROLLER}; 1 joystick(s) without a GameController mapping not used, first: \
         Ristar Test Stick (SDL_GAMECONTROLLERCONFIG can map one)"
    );
    session.check_player("joystick-only-line", "", &line);
    for button in 0..12 {
        stick.set_button(button, true);
    }
    stick.tilt(Axis::SDL_CONTROLLER_AXIS_LEFTX, i16::MIN);
    stick.push_hat_up();
    settle();
    session.check_port("joystick-only-not-used", IDLE);
    stick.close();
    machine::close();
    pads::stop_joysticks();
}

fn every_button_and_stick(session: &mut Session, pad: &Pad) {
    for (name, button, wanted) in BUTTONS {
        session.check_press(&format!("button-{name}"), pad, button, wanted);
    }
    for (name, axis, place, wanted) in STICKS {
        pad.tilt(axis, place);
        settle();
        let tilted = machine::port_a();
        pad.tilt(axis, 0);
        settle();
        let let_go = machine::port_a();
        session.cases.check(
            &format!("stick {name} {place}"),
            tilted == wanted && let_go == IDLE,
            &format!("{tilted:X?}, then {let_go:X?}"),
        );
    }
    let left_stick = [
        Axis::SDL_CONTROLLER_AXIS_LEFTX,
        Axis::SDL_CONTROLLER_AXIS_LEFTY,
    ];
    for axis in left_stick {
        pad.tilt(axis, -20000);
    }
    settle();
    session.check_port("stick diagonal up-left", UP_LEFT);
    for axis in left_stick {
        pad.tilt(axis, 0);
    }
    settle();
}

fn hot_plug(session: &mut Session) {
    const PLUGGED: &str = "hot-plug: ";
    open(c"controller-hot-plug");
    session.check_player("start-none-line", "", NO_CONTROLLER);

    let one = Pad::plug_in(ONE);
    settle();
    session.check_player("attach-after-start-line", PLUGGED, &player_1(ONE));
    every_button_and_stick(session, &one);
    session.new_lines();

    one.press(Button::SDL_CONTROLLER_BUTTON_A);
    settle();
    session.check_port("held-before-detach", machine::B);
    one.unplug();
    settle();
    session.check_port("detach-while-held-releases", IDLE);
    session.check_player("detach-line", PLUGGED, NO_CONTROLLER);

    let one = Pad::plug_in(ONE);
    settle();
    session.check_player("reattach-line", PLUGGED, &player_1(ONE));
    let start = Button::SDL_CONTROLLER_BUTTON_START;
    session.check_press("reattach-works", &one, start, machine::START);

    let two = Pad::plug_in(TWO);
    settle();
    let line = format!("{}; 1 more not used", player_1(ONE));
    session.check_player("second-pad-line", PLUGGED, &line);
    let button = Button::SDL_CONTROLLER_BUTTON_X;
    session.check_second_is_ignored("second-pad-ignored", &two, button);
    session.check_press("first-pad-still-player-1", &one, button, machine::A);

    one.unplug();
    settle();
    session.check_player("second-takes-over-line", PLUGGED, &player_1(TWO));
    let button = Button::SDL_CONTROLLER_BUTTON_B;
    session.check_press("second-pad-now-player-1", &two, button, machine::C);

    keys::RIGHT.press();
    two.press(Button::SDL_CONTROLLER_BUTTON_DPAD_UP);
    settle();
    session.check_port("keyboard-ignored-next-to-pad", machine::UP);
    two.release(Button::SDL_CONTROLLER_BUTTON_DPAD_UP);
    keys::RIGHT.release();
    settle();

    two.unplug();
    settle();
    session.check_player("last-detach-line", PLUGGED, NO_CONTROLLER);
    machine::close();
}

fn before_the_switch(session: &mut Session, pad: &Pad) {
    session.check_key(
        "keyboard-works-with-an-idle-pad",
        &keys::RETURN,
        machine::START,
    );
    let sticks = [
        (Axis::SDL_CONTROLLER_AXIS_LEFTX, EDGE - 1),
        (Axis::SDL_CONTROLLER_AXIS_LEFTY, 1 - EDGE),
        (Axis::SDL_CONTROLLER_AXIS_RIGHTX, 1 - EDGE),
        (Axis::SDL_CONTROLLER_AXIS_RIGHTY, EDGE - 1),
    ];
    for (axis, place) in sticks {
        pad.tilt(axis, place);
    }
    machine::run_frames(4);
    keys::RIGHT.press();
    settle();
    session.check_port("stick-noise-keeps-keyboard", machine::RIGHT);
    session.check_no_line("stick-noise-prints-nothing", SWITCHED);
    for (axis, _) in sticks {
        pad.tilt(axis, 0);
    }

    pad.press(Button::SDL_CONTROLLER_BUTTON_A);
    settle();
    session.check_line("first-pad-input-prints-switch-line", SWITCHED);
    session.check_port("key-held-across-switch-is-released", machine::B);
    pad.release(Button::SDL_CONTROLLER_BUTTON_A);
    settle();
    keys::RIGHT.release();
    settle();
    session.check_port("released-key-stays-released", IDLE);
}

fn after_the_switch(session: &mut Session, pad: &Pad) {
    for (index, key) in GAME_KEYS.iter().enumerate() {
        session.check_key(&format!("key-{index}-ignored-after-switch"), key, IDLE);
    }
    keys::RETURN.press();
    settle();
    let has_start = machine::poll() & START_BIT != 0;
    session.cases.check(
        "return-does-not-pause-after-switch",
        !has_start,
        "in the pad state",
    );
    session.check_port("return-not-on-the-port-after-switch", IDLE);
    keys::RETURN.release();
    settle();

    let start = Button::SDL_CONTROLLER_BUTTON_START;
    session.check_press("pad-still-works-after-switch", pad, start, machine::START);
    pad.tilt(Axis::SDL_CONTROLLER_AXIS_LEFTX, i16::MAX);
    settle();
    pad.tilt(Axis::SDL_CONTROLLER_AXIS_LEFTX, 0);
    settle();
    session.check_no_line("switch-line-printed-once", SWITCHED);
}

fn check_fullscreen(session: &mut Session, name: &str, total: u32) {
    let changes = FULLSCREEN_CHANGES.load(Ordering::Relaxed);
    let details = format!("changed {changes} time(s) in all");
    session.cases.check(name, changes == total, &details);
}

fn window_keys_after_the_switch(session: &mut Session) {
    let before = FULLSCREEN_CHANGES.load(Ordering::Relaxed);
    keys::F11.press();
    settle();
    keys::F11.release();
    settle();
    check_fullscreen(session, "f11-still-works-after-switch", before + 1);
    keys::RETURN.press_with(keys::LEFT_ALT);
    settle();
    session.check_port("alt-return-presses-nothing", IDLE);
    keys::RETURN.release();
    settle();
    check_fullscreen(session, "alt-return-still-works-after-switch", before + 2);
}

fn controller_takes_over(session: &mut Session) {
    machine::keep_keyboard(false);
    open(c"controller-takes-over");
    session.check_key(
        "keyboard-works-before-any-pad",
        &keys::RIGHT,
        machine::RIGHT,
    );
    let pad = Pad::plug_in(ONE);
    settle();
    session.new_lines();
    before_the_switch(session, &pad);
    after_the_switch(session, &pad);
    window_keys_after_the_switch(session);
    pad.unplug();
    settle();
    session.check_key("keyboard-stays-ignored-after-unplug", &keys::RIGHT, IDLE);

    keys::Q.press_with(keys::LEFT_CONTROL);
    machine::poll();
    let reason = machine::quit_reason();
    let details = format!("{reason:?}");
    session.cases.check(
        "ctrl-q-still-works-after-switch",
        reason == Some(c"Ctrl+Q"),
        &details,
    );
    machine::close();

    open(c"controller-new-session");
    session.check_key(
        "next-session-starts-with-keyboard",
        &keys::RIGHT,
        machine::RIGHT,
    );
    machine::close();
}

fn keyboard_too(session: &mut Session) {
    machine::keep_keyboard(true);
    open(c"controller-keyboard-too");
    let pad = Pad::plug_in(ONE);
    settle();
    session.new_lines();
    keys::RIGHT.press();
    pad.press(Button::SDL_CONTROLLER_BUTTON_DPAD_UP);
    settle();
    session.check_port("keyboard-too-right-with-pad-up", UP_RIGHT);
    pad.release(Button::SDL_CONTROLLER_BUTTON_DPAD_UP);
    settle();
    pad.press(Button::SDL_CONTROLLER_BUTTON_A);
    settle();
    session.check_port("keyboard-too-right-with-pad-a", RIGHT_B);
    pad.release(Button::SDL_CONTROLLER_BUTTON_A);
    keys::RIGHT.release();
    settle();
    session.check_no_line("keyboard-too-prints-no-switch-line", SWITCHED);
    session.check_key(
        "keyboard-too-return-still-start",
        &keys::RETURN,
        machine::START,
    );
    pad.unplug();
    settle();
    machine::keep_keyboard(false);
    machine::close();
}

/// Every start of SDL takes seconds where the real devices are hidden, so all but the first case share one.
fn steam_controller(session: &mut Session) {
    let advice = |name: &str| format!("ristar: {name}{STEAM_ADVICE}");
    pads::start_joysticks();
    let pad = Pad::plug_in(c"Steam Controller");
    open(c"controller-steam-at-start");
    session.check_line(
        "steam-controller-line-at-start",
        &advice("Steam Controller"),
    );
    pad.close();
    machine::close();
    pads::stop_joysticks();

    open(c"controller-steam-hot-plug");
    session.new_lines();
    for (case, name) in [
        ("steam-virtual-gamepad-no-line", c"Steam Virtual Gamepad"),
        ("other-pad-no-steam-line", ONE),
    ] {
        let pad = Pad::plug_in(name);
        settle();
        session.check_no_line(case, "desktop layout");
        pad.unplug();
        settle();
    }
    let deck = Pad::plug_in(c"Steam Deck");
    settle();
    session.check_line("steam-deck-line-on-hot-plug", &advice("Steam Deck"));
    deck.unplug();
    settle();
    let deck = Pad::plug_in(c"Steam Deck");
    settle();
    session.check_no_line("steam-line-once-per-session", "desktop layout");
    deck.unplug();
    settle();
    machine::close();
}

pub fn check(error_log: &str) -> u8 {
    pads::start_joysticks();
    let real = pads::count();
    pads::stop_joysticks();
    if real != 0 {
        stop(&format!(
            "SDL sees {real} real joystick(s), which a test must never reach"
        ));
    }
    let mut session = Session {
        cases: Cases::default(),
        error_log,
        read: 0,
    };
    two_at_start(&mut session);
    joystick_only(&mut session);
    hot_plug(&mut session);
    controller_takes_over(&mut session);
    keyboard_too(&mut session);
    steam_controller(&mut session);
    session.cases.finish()
}
