//! The queue of sound that the device plays from.

use std::env;

use crate::audio_probe::{self, Failure};
use crate::pacing::{self, DEVICE_BUFFER_FRAMES, SAMPLE_RATE, TARGET_FRAMES};
use crate::sdl::{self, Speaker};
use crate::window::{Notes, tell};

static SILENCE: [[i16; 2]; TARGET_FRAMES as usize] = [[0; 2]; TARGET_FRAMES as usize];

pub fn open_speaker() -> Result<Speaker, String> {
    Speaker::open(SAMPLE_RATE, DEVICE_BUFFER_FRAMES)
}

fn report_failure(failure: &Failure) {
    let reason = &failure.reason;
    let is_named = |name: &String| !name.is_empty();
    let asked = env::var_os("SDL_AUDIODRIVER").map(|name| name.to_string_lossy().into_owned());
    let cause = if let Some(asked) = asked.filter(is_named) {
        format!("audio driver '{asked}' (SDL_AUDIODRIVER) failed")
    } else if let Some(driver) = failure.driver.as_ref().filter(|name| is_named(name)) {
        format!("audio driver '{driver}' failed")
    } else {
        "no audio driver could start".to_string()
    };
    tell(&format!(
        "audio unavailable: {cause}: {reason}; sound is off, video only"
    ));
}

pub struct Sound {
    pub speaker: Option<Speaker>,
    is_filled_once: bool,
}

impl Sound {
    pub const OFF: Self = Self {
        speaker: None,
        is_filled_once: false,
    };

    fn try_open(can_probe: bool) -> Result<Speaker, Failure> {
        if can_probe {
            audio_probe::check()?;
        }
        let failure = |reason| Failure {
            driver: sdl::audio_driver(),
            reason,
        };
        sdl::start(sdl::AUDIO).map_err(failure)?;
        let speaker = open_speaker().map_err(failure)?;
        speaker.play();
        Ok(speaker)
    }

    pub fn open(can_probe: bool) -> Self {
        let speaker = Self::try_open(can_probe);
        Self {
            speaker: speaker.inspect_err(report_failure).ok(),
            is_filled_once: false,
        }
    }

    pub fn queued_frames(&self) -> Option<u32> {
        self.speaker.as_ref().map(Speaker::queued_frames)
    }

    pub fn submit(&mut self, sound: &[[i16; 2]], notes: &mut Notes) {
        let Some(speaker) = &self.speaker else {
            return;
        };
        let queued = speaker.queued_frames();
        notes.queued_before = queued;
        let Some(silence) = pacing::silence_before(queued, sound.len() as u32) else {
            notes.audio_dropped += 1;
            notes.queued_after = queued;
            return;
        };
        if silence > 0 {
            speaker.queue(&SILENCE[..silence as usize]);
        }
        speaker.queue(sound);
        notes.queued_after = speaker.queued_frames();
        if queued == 0 && self.is_filled_once {
            notes.audio_refills += 1;
        }
        self.is_filled_once = true;
    }
}
