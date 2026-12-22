//! The part of SDL that the game uses, behind safe functions.

use std::ffi::{CStr, c_char, c_int};
use std::mem;
use std::ptr::{self, NonNull};

use sdl2_sys as sys;
use sdl2_sys::{
    SDL_EventType, SDL_GameControllerAxis, SDL_GameControllerButton, SDL_KeyCode, SDL_WindowEventID,
};

pub const CONTROLLERS_AND_TIMER: u32 = sys::SDL_INIT_GAMECONTROLLER | sys::SDL_INIT_TIMER;
pub const VIDEO: u32 = sys::SDL_INIT_VIDEO;
pub const AUDIO: u32 = sys::SDL_INIT_AUDIO;
pub const KEY_PLACES: usize = 512;
const PICTURE_WIDTH: usize = 320;
const PICTURE_HEIGHT: usize = 224;
const PICTURE_ROW_BYTES: c_int = (PICTURE_WIDTH * size_of::<u32>()) as c_int;
const FULLSCREEN: u32 = sys::SDL_WindowFlags::SDL_WINDOW_FULLSCREEN_DESKTOP as u32;

fn text(text: *const c_char) -> Option<String> {
    // SAFETY: SDL returns null or a string, which stays as it is until the next call.
    let text = (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) })?;
    Some(text.to_string_lossy().into_owned())
}

pub fn error() -> String {
    // SAFETY: it only reads SDL's last error.
    text(unsafe { sys::SDL_GetError() }).unwrap_or_default()
}

pub fn start(parts: u32) -> Result<(), String> {
    // SAFETY: any part may be started at any time.
    let status = unsafe { sys::SDL_InitSubSystem(parts) };
    if status == 0 { Ok(()) } else { Err(error()) }
}

/// The game's own SIGINT and SIGTERM handlers give the exit its reason; SDL's would turn both into an
/// anonymous request to quit.
pub fn leave_signals_alone() {
    // SAFETY: both are strings.
    unsafe {
        sys::SDL_SetHint(
            sys::SDL_HINT_NO_SIGNAL_HANDLERS.as_ptr().cast(),
            c"1".as_ptr(),
        )
    };
}

/// Takes everything that SDL frees with it.
pub fn stop(controller: Option<Controller>, speaker: Option<Speaker>, screen: Option<Screen>) {
    if let Some(controller) = controller {
        controller.close();
    }
    if let Some(speaker) = speaker {
        speaker.close();
    }
    if let Some(screen) = screen {
        screen.close();
    }
    // SAFETY: nothing of SDL's is left in use.
    unsafe { sys::SDL_Quit() }
}

pub fn ticks() -> u64 {
    // SAFETY: it only reads the clock.
    unsafe { sys::SDL_GetPerformanceCounter() }
}

pub fn ticks_per_second() -> u64 {
    // SAFETY: it only reads a constant.
    unsafe { sys::SDL_GetPerformanceFrequency() }
}

pub fn sleep(milliseconds: u32) {
    // SAFETY: it only waits.
    unsafe { sys::SDL_Delay(milliseconds) }
}

pub struct Screen {
    window: NonNull<sys::SDL_Window>,
    renderer: NonNull<sys::SDL_Renderer>,
    texture: NonNull<sys::SDL_Texture>,
}

impl Screen {
    /// Fails with the name of the function that did.
    pub fn open(title: &CStr, scale: i32) -> Result<Self, &'static str> {
        let (width, height) = (PICTURE_WIDTH as c_int, PICTURE_HEIGHT as c_int);
        let centered = sys::SDL_WINDOWPOS_CENTERED_MASK as c_int;
        let resizable = sys::SDL_WindowFlags::SDL_WINDOW_RESIZABLE as u32;
        // SAFETY: the texts are strings, and each call gets what an earlier one made.
        unsafe {
            sys::SDL_SetHint(
                sys::SDL_HINT_RENDER_SCALE_QUALITY.as_ptr().cast(),
                c"nearest".as_ptr(),
            );
            let window = sys::SDL_CreateWindow(
                title.as_ptr(),
                centered,
                centered,
                width.wrapping_mul(scale),
                height.wrapping_mul(scale),
                resizable,
            );
            let window = NonNull::new(window).ok_or("SDL_CreateWindow")?;
            let renderer = [
                sys::SDL_RendererFlags::SDL_RENDERER_ACCELERATED,
                sys::SDL_RendererFlags::SDL_RENDERER_SOFTWARE,
            ]
            .into_iter()
            .find_map(|kind| {
                NonNull::new(sys::SDL_CreateRenderer(window.as_ptr(), -1, kind as u32))
            })
            .ok_or("SDL_CreateRenderer")?;
            sys::SDL_RenderSetLogicalSize(renderer.as_ptr(), width, height);
            let texture = sys::SDL_CreateTexture(
                renderer.as_ptr(),
                sys::SDL_PixelFormatEnum::SDL_PIXELFORMAT_XRGB8888 as u32,
                sys::SDL_TextureAccess::SDL_TEXTUREACCESS_STREAMING as c_int,
                width,
                height,
            );
            Ok(Self {
                window,
                renderer,
                texture: NonNull::new(texture).ok_or("SDL_CreateTexture")?,
            })
        }
    }

    fn close(self) {
        // SAFETY: each is open, nothing can use it after this, and what depends on another goes first.
        unsafe {
            sys::SDL_DestroyTexture(self.texture.as_ptr());
            sys::SDL_DestroyRenderer(self.renderer.as_ptr());
            sys::SDL_DestroyWindow(self.window.as_ptr());
        }
    }

    pub fn show(&self, lines: &[[u32; PICTURE_WIDTH]], width: i32) {
        let Some(picture) = lines.first_chunk::<PICTURE_HEIGHT>() else {
            return;
        };
        let shown = sys::SDL_Rect {
            x: 0,
            y: 0,
            w: width.min(PICTURE_WIDTH as c_int),
            h: PICTURE_HEIGHT as c_int,
        };
        let (renderer, texture) = (self.renderer.as_ptr(), self.texture.as_ptr());
        // SAFETY: the texture is as large as the picture.
        unsafe {
            sys::SDL_UpdateTexture(
                texture,
                ptr::null(),
                picture.as_ptr().cast(),
                PICTURE_ROW_BYTES,
            );
            sys::SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
            sys::SDL_RenderClear(renderer);
            sys::SDL_RenderCopy(renderer, texture, &raw const shown, ptr::null());
            sys::SDL_RenderPresent(renderer);
        }
    }

    pub fn toggle_fullscreen(&self) {
        let window = self.window.as_ptr();
        // SAFETY: the window is open.
        unsafe {
            let is_fullscreen = sys::SDL_GetWindowFlags(window) & FULLSCREEN != 0;
            sys::SDL_SetWindowFullscreen(window, if is_fullscreen { 0 } else { FULLSCREEN });
        }
    }
}

pub struct Key {
    code: i32,
    pub place: usize,
    modifiers: u32,
    pub is_repeat: bool,
}

impl Key {
    pub const fn is(&self, code: SDL_KeyCode) -> bool {
        self.code == code as i32
    }

    pub const fn has_control(&self) -> bool {
        self.modifiers & sys::SDL_Keymod::KMOD_CTRL.0 != 0
    }

    pub const fn has_alt(&self) -> bool {
        self.modifiers & sys::SDL_Keymod::KMOD_ALT.0 != 0
    }
}

/// Where the current layout has a key.
pub fn place_of(code: SDL_KeyCode) -> usize {
    // SAFETY: it only reads the layout.
    unsafe { sys::SDL_GetScancodeFromKey(code as i32) as usize }
}

pub enum Event {
    Quit,
    WindowClosed,
    FocusLost,
    ControllersChanged,
    KeyDown(Key),
    KeyUp(Key),
    Other,
}

const QUIT: u32 = SDL_EventType::SDL_QUIT as u32;
const WINDOW_EVENT: u32 = SDL_EventType::SDL_WINDOWEVENT as u32;
const JOYSTICK_ADDED: u32 = SDL_EventType::SDL_JOYDEVICEADDED as u32;
const JOYSTICK_REMOVED: u32 = SDL_EventType::SDL_JOYDEVICEREMOVED as u32;
const CONTROLLER_ADDED: u32 = SDL_EventType::SDL_CONTROLLERDEVICEADDED as u32;
const CONTROLLER_REMOVED: u32 = SDL_EventType::SDL_CONTROLLERDEVICEREMOVED as u32;
const KEY_DOWN: u32 = SDL_EventType::SDL_KEYDOWN as u32;
const KEY_UP: u32 = SDL_EventType::SDL_KEYUP as u32;
const CLOSED: u32 = SDL_WindowEventID::SDL_WINDOWEVENT_CLOSE as u32;
const FOCUS_LOST: u32 = SDL_WindowEventID::SDL_WINDOWEVENT_FOCUS_LOST as u32;

/// Only for a key event.
fn key(event: &sys::SDL_Event) -> Key {
    // SAFETY: any bytes are numbers. SDL can send a scancode that the binding's enum lacks, so it is
    // read as a number too.
    unsafe {
        let key = event.key;
        Key {
            code: key.keysym.sym,
            place: (&raw const event.key.keysym.scancode).cast::<u32>().read() as usize,
            modifiers: u32::from(key.keysym.mod_),
            is_repeat: key.repeat != 0,
        }
    }
}

pub fn next_event() -> Option<Event> {
    // SAFETY: an event is plain numbers, for which zero is valid, and SDL fills in the kind it names.
    let (event, kind) = unsafe {
        let mut event: sys::SDL_Event = mem::zeroed();
        if sys::SDL_PollEvent(&raw mut event) == 0 {
            return None;
        }
        let kind = event.type_;
        (event, kind)
    };
    Some(match kind {
        QUIT => Event::Quit,
        // SAFETY: any bytes are numbers.
        WINDOW_EVENT => match u32::from(unsafe { event.window.event }) {
            CLOSED => Event::WindowClosed,
            FOCUS_LOST => Event::FocusLost,
            _ => Event::Other,
        },
        JOYSTICK_ADDED | JOYSTICK_REMOVED | CONTROLLER_ADDED | CONTROLLER_REMOVED => {
            Event::ControllersChanged
        }
        KEY_DOWN => Event::KeyDown(key(&event)),
        KEY_UP => Event::KeyUp(key(&event)),
        _ => Event::Other,
    })
}

/// Every joystick there is. The rest of SDL calls it by its index until one is plugged in or out.
pub fn joysticks() -> std::ops::Range<c_int> {
    // SAFETY: it only counts.
    0..unsafe { sys::SDL_NumJoysticks() }
}

pub fn is_controller(joystick: c_int) -> bool {
    // SAFETY: SDL checks the index.
    unsafe { sys::SDL_IsGameController(joystick) == sys::SDL_bool::SDL_TRUE }
}

pub fn joystick_name(joystick: c_int) -> Option<String> {
    // SAFETY: SDL checks the index.
    text(unsafe { sys::SDL_JoystickNameForIndex(joystick) })
}

pub fn joystick_id(joystick: c_int) -> i32 {
    // SAFETY: SDL checks the index.
    unsafe { sys::SDL_JoystickGetDeviceInstanceID(joystick) }
}

pub struct Controller(NonNull<sys::SDL_GameController>);

impl Controller {
    pub fn open(joystick: c_int) -> Option<Self> {
        // SAFETY: SDL checks the index.
        NonNull::new(unsafe { sys::SDL_GameControllerOpen(joystick) }).map(Self)
    }

    pub fn close(self) {
        // SAFETY: the controller is open, and nothing can use it after this.
        unsafe { sys::SDL_GameControllerClose(self.0.as_ptr()) }
    }

    pub fn is_attached(&self) -> bool {
        // SAFETY: the controller is open.
        unsafe { sys::SDL_GameControllerGetAttached(self.0.as_ptr()) == sys::SDL_bool::SDL_TRUE }
    }

    pub fn id(&self) -> i32 {
        // SAFETY: the controller is open.
        unsafe { sys::SDL_JoystickInstanceID(sys::SDL_GameControllerGetJoystick(self.0.as_ptr())) }
    }

    pub fn name(&self) -> Option<String> {
        // SAFETY: the controller is open.
        text(unsafe { sys::SDL_JoystickName(sys::SDL_GameControllerGetJoystick(self.0.as_ptr())) })
    }

    pub fn is_pressed(&self, button: SDL_GameControllerButton) -> bool {
        // SAFETY: the controller is open.
        unsafe { sys::SDL_GameControllerGetButton(self.0.as_ptr(), button) != 0 }
    }

    pub fn stick(&self, axis: SDL_GameControllerAxis) -> i16 {
        // SAFETY: the controller is open.
        unsafe { sys::SDL_GameControllerGetAxis(self.0.as_ptr(), axis) }
    }
}

pub fn audio_driver() -> Option<String> {
    // SAFETY: it only reads the driver's name.
    text(unsafe { sys::SDL_GetCurrentAudioDriver() })
}

pub struct Speaker(sys::SDL_AudioDeviceID);

impl Speaker {
    /// Stereo with 16 bits a sample, silent until it is told to play.
    pub fn open(sample_rate: u32, buffer_frames: u32) -> Result<Self, String> {
        // SAFETY: the specification is plain numbers and an absent callback, for which zero is valid.
        let device = unsafe {
            let mut wanted: sys::SDL_AudioSpec = mem::zeroed();
            wanted.freq = sample_rate as c_int;
            wanted.format = sys::AUDIO_S16SYS as sys::SDL_AudioFormat;
            wanted.channels = 2;
            wanted.samples = buffer_frames as u16;
            let mut opened = mem::zeroed();
            sys::SDL_OpenAudioDevice(ptr::null(), 0, &raw const wanted, &raw mut opened, 0)
        };
        if device == 0 {
            Err(error())
        } else {
            Ok(Self(device))
        }
    }

    fn close(self) {
        // SAFETY: the device is open, and nothing can use it after this.
        unsafe { sys::SDL_CloseAudioDevice(self.0) }
    }

    pub fn play(&self) {
        // SAFETY: the device is open.
        unsafe { sys::SDL_PauseAudioDevice(self.0, 0) }
    }

    pub fn queued_frames(&self) -> u32 {
        // SAFETY: the device is open.
        unsafe { sys::SDL_GetQueuedAudioSize(self.0) / size_of::<[i16; 2]>() as u32 }
    }

    pub fn queue(&self, sound: &[[i16; 2]]) {
        // SAFETY: the pointer and the size are those of the sound, which SDL copies.
        unsafe { sys::SDL_QueueAudio(self.0, sound.as_ptr().cast(), size_of_val(sound) as u32) };
    }
}
