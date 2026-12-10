#include "platform.h"
#include "audio.h"
#include "hw.h"
#include "movie.h"
#include "run.h"

#include <SDL.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

const int plat_test_configurations = 0;

enum {
  LOGICAL_W = 320,
  LOGICAL_H = 224,
  AUDIO_FREQ = AUDIO_OUTPUT_RATE,
  AUDIO_CHANNELS = 2,
  AUDIO_BYTES_PER_FRAME = AUDIO_CHANNELS * (int)sizeof(int16_t),
  AUDIO_DEVICE_FRAMES = 1024,
  AUDIO_TARGET_FRAMES = 3 * AUDIO_DEVICE_FRAMES,
  AUDIO_MAX_QUEUED_FRAMES = AUDIO_FREQ / 4,
  STICK_THRESHOLD = 13107,
};

struct key_binding {
  SDL_Keycode sym;
  unsigned button;
};

static const struct key_binding key_bindings[] = {
  { SDLK_UP, PAD_UP },     { SDLK_DOWN, PAD_DOWN },
  { SDLK_LEFT, PAD_LEFT }, { SDLK_RIGHT, PAD_RIGHT },
  { SDLK_a, PAD_A },       { SDLK_z, PAD_A },
  { SDLK_s, PAD_B },       { SDLK_x, PAD_B },
  { SDLK_d, PAD_C },       { SDLK_c, PAD_C },
  { SDLK_RETURN, PAD_START },
};

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static SDL_GameController *controller;
static SDL_AudioDeviceID audio_device;
static int quit_requested;
static uint8_t key_down[SDL_NUM_SCANCODES];
static unsigned key_buttons;
static uint64_t pace_freq;
static double pace_frame_ticks;
static double pace_queue_level = AUDIO_TARGET_FRAMES;
static uint64_t pace_next;

static unsigned key_button_mask(SDL_Keycode sym)
{
  for (unsigned i = 0; i < sizeof key_bindings / sizeof key_bindings[0]; i++)
    if (key_bindings[i].sym == sym) return key_bindings[i].button;
  return 0;
}

static void update_key_buttons(void)
{
  key_buttons = 0;
  for (unsigned i = 0; i < sizeof key_bindings / sizeof key_bindings[0]; i++)
    if (key_down[SDL_GetScancodeFromKey(key_bindings[i].sym)])
      key_buttons |= key_bindings[i].button;
}

static void set_key_down(SDL_Scancode scancode, int down)
{
  if ((unsigned)scancode >= SDL_NUM_SCANCODES) return;
  key_down[scancode] = (uint8_t)down;
  update_key_buttons();
}

static void release_all_keys(void)
{
  memset(key_down, 0, sizeof key_down);
  key_buttons = 0;
}

static void toggle_fullscreen(void)
{
  Uint32 flags;

  if (!window) return;
  flags = SDL_GetWindowFlags(window);
  SDL_SetWindowFullscreen(window,
                          (flags & SDL_WINDOW_FULLSCREEN_DESKTOP) ? 0 : SDL_WINDOW_FULLSCREEN_DESKTOP);
}

static void open_first_controller(void)
{
  int count = SDL_NumJoysticks();

  for (int i = 0; i < count; i++) {
    if (SDL_IsGameController(i)) {
      controller = SDL_GameControllerOpen(i);
      if (controller) return;
    }
  }
}

static void pump_events(void)
{
  SDL_Event e;

  while (SDL_PollEvent(&e)) {
    switch (e.type) {
      case SDL_QUIT:
        quit_requested = 1;
        break;
      case SDL_WINDOWEVENT:
        if (e.window.event == SDL_WINDOWEVENT_CLOSE) quit_requested = 1;
        else if (e.window.event == SDL_WINDOWEVENT_FOCUS_LOST) release_all_keys();
        break;
      case SDL_CONTROLLERDEVICEADDED:
        if (!controller && SDL_IsGameController(e.cdevice.which))
          controller = SDL_GameControllerOpen(e.cdevice.which);
        break;
      case SDL_CONTROLLERDEVICEREMOVED:
        if (controller && e.cdevice.which == SDL_JoystickInstanceID(SDL_GameControllerGetJoystick(controller))) {
          SDL_GameControllerClose(controller);
          controller = NULL;
        }
        break;
      case SDL_KEYDOWN:
        if (e.key.repeat) break;
        if (e.key.keysym.sym == SDLK_ESCAPE) {
          quit_requested = 1;
          break;
        }
        if (e.key.keysym.sym == SDLK_F11 ||
            (e.key.keysym.sym == SDLK_RETURN && (e.key.keysym.mod & KMOD_ALT))) {
          toggle_fullscreen();
          break;
        }
        if (key_button_mask(e.key.keysym.sym))
          set_key_down(e.key.keysym.scancode, 1);
        break;
      case SDL_KEYUP:
        if (key_button_mask(e.key.keysym.sym))
          set_key_down(e.key.keysym.scancode, 0);
        break;
      default:
        break;
    }
  }
}

/* One line; ./play keys on "audio unavailable: " and shows what follows. */
static void report_sound_off(const char *why)
{
  const char *asked = getenv("SDL_AUDIODRIVER");
  const char *current = SDL_GetCurrentAudioDriver();

  if (asked && *asked)
    fprintf(stderr, "ristar: audio unavailable: audio driver '%s' (SDL_AUDIODRIVER) failed: %s; "
                    "sound is off, video only\n", asked, why);
  else if (current)
    fprintf(stderr, "ristar: audio unavailable: audio driver '%s' failed: %s; sound is off, video only\n",
            current, why);
  else
    fprintf(stderr, "ristar: audio unavailable: no audio driver could start: %s; sound is off, video only\n",
            why);
}

static void open_audio(void)
{
  SDL_AudioSpec want, have;

  if (SDL_InitSubSystem(SDL_INIT_AUDIO) != 0) {
    report_sound_off(SDL_GetError());
    return;
  }
  SDL_zero(want);
  want.freq = AUDIO_FREQ;
  want.format = AUDIO_S16SYS;
  want.channels = AUDIO_CHANNELS;
  want.samples = AUDIO_DEVICE_FRAMES;
  audio_device = SDL_OpenAudioDevice(NULL, 0, &want, &have, 0);
  if (audio_device == 0) {
    report_sound_off(SDL_GetError());
    return;
  }
  SDL_PauseAudioDevice(audio_device, 0);
}

static void report_no_video(const char *what)
{
  static const char *const display_variables[] = { "DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR" };

  fprintf(stderr, "ristar: cannot open a window: %s failed: %s\n", what, SDL_GetError());
  fprintf(stderr, "ristar: checked");
  for (unsigned i = 0; i < sizeof display_variables / sizeof display_variables[0]; i++) {
    const char *value = getenv(display_variables[i]);
    fprintf(stderr, " %s=%s", display_variables[i], value && *value ? value : "(unset)");
  }
  fprintf(stderr, "\nristar: start the game with ./play, which finds the display for you\n");
}

int plat_init(const char *title, int scale)
{
  if (scale < 1) scale = 1;
  if (SDL_Init(SDL_INIT_GAMECONTROLLER | SDL_INIT_TIMER) != 0) {
    fprintf(stderr, "plat_init: SDL_Init failed: %s\n", SDL_GetError());
    return 0;
  }
  if (SDL_InitSubSystem(SDL_INIT_VIDEO) != 0) {
    report_no_video("SDL video");
    return 0;
  }
  SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "nearest");
  window = SDL_CreateWindow(title, SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                            LOGICAL_W * scale, LOGICAL_H * scale, SDL_WINDOW_RESIZABLE);
  if (!window) {
    report_no_video("SDL_CreateWindow");
    return 0;
  }
  renderer = SDL_CreateRenderer(window, -1, SDL_RENDERER_ACCELERATED);
  if (!renderer) renderer = SDL_CreateRenderer(window, -1, SDL_RENDERER_SOFTWARE);
  if (!renderer) {
    fprintf(stderr, "plat_init: SDL_CreateRenderer failed: %s\n", SDL_GetError());
    return 0;
  }
  SDL_RenderSetLogicalSize(renderer, LOGICAL_W, LOGICAL_H);
  texture = SDL_CreateTexture(renderer, SDL_PIXELFORMAT_XRGB8888, SDL_TEXTUREACCESS_STREAMING,
                              LOGICAL_W, LOGICAL_H);
  if (!texture) {
    fprintf(stderr, "plat_init: SDL_CreateTexture failed: %s\n", SDL_GetError());
    return 0;
  }
  quit_requested = 0;
  release_all_keys();
  open_audio();
  open_first_controller();
  return 1;
}

void plat_shutdown(void)
{
  if (controller) {
    SDL_GameControllerClose(controller);
    controller = NULL;
  }
  if (audio_device) {
    SDL_CloseAudioDevice(audio_device);
    audio_device = 0;
  }
  if (texture) {
    SDL_DestroyTexture(texture);
    texture = NULL;
  }
  if (renderer) {
    SDL_DestroyRenderer(renderer);
    renderer = NULL;
  }
  if (window) {
    SDL_DestroyWindow(window);
    window = NULL;
  }
  SDL_Quit();
  pace_freq = 0;
  pace_next = 0;
  pace_queue_level = AUDIO_TARGET_FRAMES;
}

void plat_present(const uint32_t *pixels, int width, int height)
{
  SDL_Rect src;

  if (!renderer || !texture || !pixels) return;
  if (width <= 0 || height <= 0) return;
  if (width > LOGICAL_W) width = LOGICAL_W;
  if (height > LOGICAL_H) height = LOGICAL_H;
  SDL_UpdateTexture(texture, NULL, pixels, LOGICAL_W * (int)sizeof(uint32_t));
  SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
  SDL_RenderClear(renderer);
  src.x = 0;
  src.y = 0;
  src.w = width;
  src.h = height;
  SDL_RenderCopy(renderer, texture, &src, NULL);
  SDL_RenderPresent(renderer);
}

unsigned plat_poll_pad(int player)
{
  unsigned buttons;
  Sint16 x, y;

  pump_events();
  if (player != 0) return 0;
  buttons = key_buttons;
  if (!controller) return buttons;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_UP)) buttons |= PAD_UP;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_DOWN)) buttons |= PAD_DOWN;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_LEFT)) buttons |= PAD_LEFT;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_DPAD_RIGHT)) buttons |= PAD_RIGHT;
  x = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTX);
  y = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTY);
  if (x <= -STICK_THRESHOLD) buttons |= PAD_LEFT;
  if (x >= STICK_THRESHOLD) buttons |= PAD_RIGHT;
  if (y <= -STICK_THRESHOLD) buttons |= PAD_UP;
  if (y >= STICK_THRESHOLD) buttons |= PAD_DOWN;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_X)) buttons |= PAD_A;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_A)) buttons |= PAD_B;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_B)) buttons |= PAD_C;
  if (SDL_GameControllerGetButton(controller, SDL_CONTROLLER_BUTTON_START)) buttons |= PAD_START;
  return buttons;
}

int plat_quit_requested(void)
{
  return quit_requested;
}

static uint32_t audio_queued_frames(void)
{
  return SDL_GetQueuedAudioSize(audio_device) / AUDIO_BYTES_PER_FRAME;
}

void plat_audio_submit(const int16_t *stereo_samples, int frame_count)
{
  static const int16_t silence[2 * AUDIO_TARGET_FRAMES];
  uint32_t queued;

  if (!audio_device || !stereo_samples || frame_count <= 0) return;
  queued = audio_queued_frames();
  if (queued > AUDIO_MAX_QUEUED_FRAMES) return;
  /* An empty queue means the device ran dry (or has just opened): refill the
     cushion at once instead of crackling until the pacing catches up. */
  if (queued == 0 && (uint32_t)frame_count < AUDIO_TARGET_FRAMES)
    SDL_QueueAudio(audio_device, silence,
                   (AUDIO_TARGET_FRAMES - (uint32_t)frame_count) * AUDIO_BYTES_PER_FRAME);
  SDL_QueueAudio(audio_device, stereo_samples, (Uint32)frame_count * AUDIO_BYTES_PER_FRAME);
}

/* The sound device's clock is the real one: a game frame lasts as long as the
   audio it produced plays on the device, so the frame time follows the queue
   level.  The device drains in whole buffers, hence the smoothing; the clamp
   bounds how far a wrong device clock can speed up or slow down the game
   (SDL's dummy driver runs about 1% fast). */
static uint64_t paced_interval(void)
{
  double correction;

  if (!audio_device) return (uint64_t)pace_frame_ticks;
  pace_queue_level += ((double)audio_queued_frames() - pace_queue_level) / 16.0;
  correction = (pace_queue_level - AUDIO_TARGET_FRAMES) / (AUDIO_FREQ / 2.0);
  if (correction > 0.02) correction = 0.02;
  if (correction < -0.02) correction = -0.02;
  return (uint64_t)(pace_frame_ticks * (1.0 + correction));
}

void plat_pace_frame(void)
{
  uint64_t now;
  uint64_t remaining_ms;

  if (!pace_freq) {
    pace_freq = SDL_GetPerformanceFrequency();
    pace_frame_ticks = (double)pace_freq * HW_FRAME_MCLK / AUDIO_MASTER_CLOCK;
    pace_next = SDL_GetPerformanceCounter();
  }
  now = SDL_GetPerformanceCounter();
  if (now > pace_next + pace_freq / 10) pace_next = now;
  pace_next += paced_interval();
  for (;;) {
    now = SDL_GetPerformanceCounter();
    if (now >= pace_next) break;
    remaining_ms = (pace_next - now) * 1000 / pace_freq;
    SDL_Delay(remaining_ms ? (Uint32)remaining_ms : 1);
  }
}
