#include "hw.h"
#include "movie.h"
#include "platform.h"

#include <SDL.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct binding {
  SDL_Keycode sym;
  unsigned button;
};

static const struct binding bindings[] = {
  { SDLK_UP, PAD_UP },     { SDLK_DOWN, PAD_DOWN },
  { SDLK_LEFT, PAD_LEFT }, { SDLK_RIGHT, PAD_RIGHT },
  { SDLK_a, PAD_A },       { SDLK_z, PAD_A },
  { SDLK_s, PAD_B },       { SDLK_x, PAD_B },
  { SDLK_d, PAD_C },       { SDLK_c, PAD_C },
  { SDLK_RETURN, PAD_START },
};

struct pad_binding {
  unsigned button;
  SDL_GameControllerButton pad_button;
};

static const struct pad_binding pad_bindings[] = {
  { PAD_UP, SDL_CONTROLLER_BUTTON_DPAD_UP },     { PAD_DOWN, SDL_CONTROLLER_BUTTON_DPAD_DOWN },
  { PAD_LEFT, SDL_CONTROLLER_BUTTON_DPAD_LEFT }, { PAD_RIGHT, SDL_CONTROLLER_BUTTON_DPAD_RIGHT },
  { PAD_A, SDL_CONTROLLER_BUTTON_X },            { PAD_B, SDL_CONTROLLER_BUTTON_A },
  { PAD_C, SDL_CONTROLLER_BUTTON_B },            { PAD_START, SDL_CONTROLLER_BUTTON_START },
};

enum quit_kind { QUIT_NONE, QUIT_ESCAPE, QUIT_CTRL_Q, QUIT_CLOSE, QUIT_SDL };

static struct movie script;
static int configured;
static int have_script;
static unsigned script_frame = ~0u;
static unsigned script_mask;
static enum quit_kind quit_kind;
static unsigned quit_frame;
static int quit_sent;
static unsigned key_events;
static unsigned noise_every;
static unsigned window_events;
static struct movie pad_script;
static int have_pad_script;
static SDL_Joystick *script_pad;
static unsigned pad_mask;
static unsigned pad_changes;
static unsigned stall_frame, stall_ms;
static int stalled;

int __real_SDL_PollEvent(SDL_Event *event);

static void die(const char *message)
{
  fprintf(stderr, "sdl-input: %s\n", message);
  exit(3);
}

static void push_key_with(SDL_Keycode sym, int down, Uint16 mod)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = down ? SDL_KEYDOWN : SDL_KEYUP;
  e.key.state = down ? SDL_PRESSED : SDL_RELEASED;
  e.key.repeat = 0;
  e.key.keysym.sym = sym;
  e.key.keysym.scancode = SDL_GetScancodeFromKey(sym);
  e.key.keysym.mod = mod;
  if (SDL_PushEvent(&e) < 0) die("SDL_PushEvent rejected a key event");
  key_events++;
}

static void push_key(SDL_Keycode sym, int down)
{
  push_key_with(sym, down, KMOD_NONE);
}

static void push_window_event(Uint8 event, int data1, int data2)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = SDL_WINDOWEVENT;
  e.window.event = event;
  e.window.data1 = data1;
  e.window.data2 = data2;
  if (SDL_PushEvent(&e) < 0) die("SDL_PushEvent rejected a window event");
  window_events++;
}

static void push_window_noise(unsigned frame)
{
  push_window_event(SDL_WINDOWEVENT_FOCUS_LOST, 0, 0);
  push_window_event(SDL_WINDOWEVENT_HIDDEN, 0, 0);
  push_window_event(SDL_WINDOWEVENT_SHOWN, 0, 0);
  push_window_event(SDL_WINDOWEVENT_RESIZED, 320 + (int)(frame % 640), 224 + (int)(frame % 448));
  push_window_event(SDL_WINDOWEVENT_EXPOSED, 0, 0);
  push_window_event(SDL_WINDOWEVENT_FOCUS_GAINED, 0, 0);
}

static void push_window_close(void)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = SDL_WINDOWEVENT;
  e.window.event = SDL_WINDOWEVENT_CLOSE;
  if (SDL_PushEvent(&e) < 0) die("SDL_PushEvent rejected the window close event");
  key_events++;
}

static void push_sdl_quit(void)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = SDL_QUIT;
  if (SDL_PushEvent(&e) < 0) die("SDL_PushEvent rejected the quit event");
  key_events++;
}

static const char *quit_name(void)
{
  switch (quit_kind) {
    case QUIT_ESCAPE: return "escape";
    case QUIT_CTRL_Q: return "ctrlq";
    case QUIT_CLOSE: return "close";
    case QUIT_SDL: return "quit";
    default: return "none";
  }
}

static void report(void)
{
  if (!configured) return;
  printf("script: movie=%s quit=%s quit_frame=%u key_events=%u window_events=%u pad_movie=%s pad_changes=%u\n",
         have_script ? "yes" : "no", quit_name(), quit_frame, key_events, window_events,
         have_pad_script ? "yes" : "no", pad_changes);
}

/* A virtual pad inside this process only: nothing outside it can see SDL's
   virtual joysticks. */
static void attach_script_pad(void)
{
  SDL_VirtualJoystickDesc desc;
  int index;

  SDL_zero(desc);
  desc.version = SDL_VIRTUAL_JOYSTICK_DESC_VERSION;
  desc.type = SDL_JOYSTICK_TYPE_GAMECONTROLLER;
  desc.name = "Ristar Script Pad";
  desc.nbuttons = SDL_CONTROLLER_BUTTON_MAX;
  desc.naxes = SDL_CONTROLLER_AXIS_MAX;
  desc.button_mask = (1u << SDL_CONTROLLER_BUTTON_MAX) - 1;
  desc.axis_mask = (1u << SDL_CONTROLLER_AXIS_MAX) - 1;
  index = SDL_JoystickAttachVirtualEx(&desc);
  script_pad = index >= 0 ? SDL_JoystickOpen(index) : NULL;
  if (!script_pad) die("cannot attach the virtual pad for SDL_INPUT_PAD_MOVIE");
}

static void script_pad_frame(unsigned frame)
{
  unsigned want = movie_buttons(&pad_script, frame);

  if (want == pad_mask) return;
  for (unsigned i = 0; i < sizeof pad_bindings / sizeof pad_bindings[0]; i++)
    SDL_JoystickSetVirtualButton(script_pad, pad_bindings[i].pad_button, (want & pad_bindings[i].button) != 0);
  pad_mask = want;
  pad_changes++;
}

static void configure(void)
{
  const char *movie_path = getenv("SDL_INPUT_MOVIE");
  const char *pad_movie_path = getenv("SDL_INPUT_PAD_MOVIE");
  const char *quit_spec = getenv("SDL_INPUT_QUIT");
  const char *noise = getenv("SDL_INPUT_WINDOW_NOISE");
  const char *stall = getenv("SDL_INPUT_STALL");

  configured = 1;
  atexit(report);
  if (movie_path && *movie_path) {
    if (!movie_load(&script, movie_path)) die("cannot read the input script");
    have_script = 1;
  }
  if (pad_movie_path && *pad_movie_path) {
    if (!movie_load(&pad_script, pad_movie_path)) die("cannot read the pad script");
    have_pad_script = 1;
    attach_script_pad();
  }
  if (stall && *stall && sscanf(stall, "%u:%u", &stall_frame, &stall_ms) != 2)
    die("SDL_INPUT_STALL must look like FRAME:MILLISECONDS");
  if (noise && *noise) noise_every = (unsigned)strtoul(noise, NULL, 0);
  if (quit_spec && *quit_spec) {
    char kind[16];

    if (sscanf(quit_spec, "%15[^@]@%u", kind, &quit_frame) != 2)
      die("SDL_INPUT_QUIT must look like escape@FRAME, ctrlq@FRAME, close@FRAME or quit@FRAME");
    if (!strcmp(kind, "escape")) quit_kind = QUIT_ESCAPE;
    else if (!strcmp(kind, "ctrlq")) quit_kind = QUIT_CTRL_Q;
    else if (!strcmp(kind, "close")) quit_kind = QUIT_CLOSE;
    else if (!strcmp(kind, "quit")) quit_kind = QUIT_SDL;
    else die("SDL_INPUT_QUIT must look like escape@FRAME, ctrlq@FRAME, close@FRAME or quit@FRAME");
  }
}

static void script_frame_events(unsigned frame)
{
  unsigned want = movie_buttons(&script, frame);
  unsigned changed = want ^ script_mask;
  unsigned done = 0;

  for (unsigned i = 0; i < sizeof bindings / sizeof bindings[0]; i++) {
    unsigned bit = bindings[i].button;

    if (!(changed & bit) || (done & bit)) continue;
    done |= bit;
    push_key(bindings[i].sym, (want & bit) != 0);
  }
  script_mask = want;
}

int __wrap_SDL_PollEvent(SDL_Event *event)
{
  if (!configured) configure();
  if (hw_frame != script_frame) {
    script_frame = hw_frame;
    if (have_script) script_frame_events(hw_frame);
    if (have_pad_script) script_pad_frame(hw_frame);
    /* Blocks the game's thread the way a slow call would, so the sound
       device runs dry while the game is late. */
    if (stall_ms && !stalled && hw_frame >= stall_frame) {
      stalled = 1;
      SDL_Delay(stall_ms);
    }
    if (noise_every && hw_frame && hw_frame % noise_every == 0) push_window_noise(hw_frame);
  }
  if (quit_kind != QUIT_NONE && !quit_sent && hw_frame >= quit_frame) {
    quit_sent = 1;
    if (quit_kind == QUIT_ESCAPE) {
      push_key(SDLK_ESCAPE, 1);
      push_key(SDLK_ESCAPE, 0);
    } else if (quit_kind == QUIT_CTRL_Q) {
      push_key_with(SDLK_LCTRL, 1, KMOD_LCTRL);
      push_key_with(SDLK_q, 1, KMOD_LCTRL);
    } else if (quit_kind == QUIT_CLOSE) push_window_close();
    else push_sdl_quit();
  }
  return __real_SDL_PollEvent(event);
}

void __wrap_plat_pace_frame(void)
{
}
