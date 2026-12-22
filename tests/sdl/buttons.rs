//! Every key reaches port A as its button, and only while it is held.

use crate::cases::Cases;
use crate::keys::{self, Key};
use crate::machine::{self, IDLE, Port};

const KEYS: [(&str, Key, Port); 11] = [
    ("Up", keys::UP, machine::UP),
    ("Down", keys::DOWN, machine::DOWN),
    ("Left", keys::LEFT, machine::LEFT),
    ("Right", keys::RIGHT, machine::RIGHT),
    ("A", keys::A, machine::A),
    ("Z", keys::Z, machine::A),
    ("S", keys::S, machine::B),
    ("X", keys::X, machine::B),
    ("D", keys::D, machine::C),
    ("C", keys::C, machine::C),
    ("Return", keys::RETURN, machine::START),
];

/// What port A read in each of the next frames.
fn port_a_for(frames: u32) -> Vec<Port> {
    let read = |_| {
        let port = machine::port_a();
        machine::run_frames(1);
        port
    };
    (0..frames).map(read).collect()
}

pub fn check() -> u8 {
    let mut cases = Cases::default();
    machine::open(c"sdl-input-buttons");
    machine::run_frames(1);
    for (name, key, pressed) in &KEYS {
        key.press();
        machine::run_frames(1);
        let held = port_a_for(3);
        cases.check(
            &format!("hold-{name}"),
            held == [*pressed; 3],
            &format!("{held:X?}"),
        );
        key.release();
        machine::run_frames(1);
        let released = port_a_for(2);
        cases.check(
            &format!("release-{name}"),
            released == [IDLE; 2],
            &format!("{released:X?}"),
        );
    }
    cases.check(
        "port-b-idle",
        machine::port_b() == IDLE,
        "the keyboard is player 1's alone",
    );

    keys::Z.press();
    machine::run_frames(1);
    keys::A.press();
    machine::run_frames(1);
    keys::A.release();
    machine::run_frames(1);
    cases.check(
        "synonym-hold",
        machine::port_a() == machine::A,
        "A was released while Z is still held",
    );
    keys::Z.release();
    machine::run_frames(1);
    cases.check(
        "synonym-release",
        machine::port_a() == IDLE,
        "both keys were released",
    );

    keys::RIGHT.press();
    machine::run_frames(1);
    keys::lose_focus();
    machine::run_frames(1);
    cases.check(
        "focus-lost",
        machine::port_a() == IDLE,
        "Right was held when the focus went",
    );
    machine::close();
    cases.finish()
}
