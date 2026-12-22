//! The game without a window, a sound device or a player. This library holds all the Rust of the program.

#[unsafe(no_mangle)]
extern "C" fn main() -> ! {
    ristar_platform::play(None)
}
