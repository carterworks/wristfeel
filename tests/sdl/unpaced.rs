use ristar_platform::window::Window;
use ristar_platform::{FrameNotes, Picture};
use ristar_window::SdlWindow;

use crate::typist;

/// The real window, except that the time between two frames goes to the typist.
pub struct Unpaced(SdlWindow);

impl Unpaced {
    pub fn closed() -> Self {
        Self(SdlWindow::closed())
    }
}

impl Window for Unpaced {
    fn open(&mut self, scale: i32, keeps_keyboard: bool) -> bool {
        self.0.open(scale, keeps_keyboard)
    }

    fn close(&mut self) {
        self.0.close();
    }

    fn present(&mut self, picture: &Picture) {
        self.0.present(picture);
    }

    fn buttons(&mut self, player: i32) -> u32 {
        self.0.buttons(player)
    }

    fn quit_reason(&self) -> Option<&'static str> {
        self.0.quit_reason()
    }

    fn play(&mut self, samples: &[[i16; 2]]) {
        self.0.play(samples);
    }

    fn wait_for_next_frame(&mut self) {
        typist::type_next_frame();
    }

    fn take_notes(&mut self) -> FrameNotes {
        self.0.take_notes()
    }
}
