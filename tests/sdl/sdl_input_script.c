/* Linked into the SDL game: types a movie as key events (SDL_INPUT_MOVIE), and quits at frame 40
   in the way SDL_INPUT_QUIT names. */
#include "hw.h"
#include "movie.h"
#include "platform.h"

#include <SDL.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { QUIT_FRAME = 40 };

static const struct { SDL_Keycode key; unsigned button; } bindings[] = {
  { SDLK_UP, PAD_UP },     { SDLK_DOWN, PAD_DOWN },
  { SDLK_LEFT, PAD_LEFT }, { SDLK_RIGHT, PAD_RIGHT },
  { SDLK_a, PAD_A },       { SDLK_s, PAD_B },
  { SDLK_d, PAD_C },       { SDLK_RETURN, PAD_START },
};

static struct movie script;
static const char *quit;

int __real_SDL_PollEvent(SDL_Event *event);

static void push(SDL_Event event)
{
  if (SDL_PushEvent(&event) >= 0) return;
  fprintf(stderr, "sdl-input: SDL_PushEvent rejected an event\n");
  exit(3);
}

static void push_key(SDL_Keycode key, int down, Uint16 modifiers)
{
  SDL_Event e = { .type = down ? SDL_KEYDOWN : SDL_KEYUP };

  e.key.state = down ? SDL_PRESSED : SDL_RELEASED;
  e.key.keysym.sym = key;
  e.key.keysym.scancode = SDL_GetScancodeFromKey(key);
  e.key.keysym.mod = modifiers;
  push(e);
}

static void push_quit(void)
{
  if (!strcmp(quit, "escape")) {
    push_key(SDLK_ESCAPE, 1, KMOD_NONE);
    push_key(SDLK_ESCAPE, 0, KMOD_NONE);
  } else if (!strcmp(quit, "ctrlq")) {
    push_key(SDLK_q, 1, KMOD_LCTRL);
  } else if (!strcmp(quit, "close")) {
    SDL_Event e = { .type = SDL_WINDOWEVENT };

    e.window.event = SDL_WINDOWEVENT_CLOSE;
    push(e);
  } else {
    push((SDL_Event){ .type = SDL_QUIT });
  }
}

static void script_frame(unsigned frame)
{
  static unsigned held;
  unsigned want = movie_buttons(&script, frame);

  for (unsigned i = 0; i < sizeof bindings / sizeof bindings[0]; i++)
    if ((want ^ held) & bindings[i].button) push_key(bindings[i].key, (want & bindings[i].button) != 0, KMOD_NONE);
  held = want;
}

int __wrap_SDL_PollEvent(SDL_Event *event)
{
  static unsigned last_frame = ~0u;

  if (last_frame == ~0u) {
    const char *movie = getenv("SDL_INPUT_MOVIE");

    quit = getenv("SDL_INPUT_QUIT");
    if (movie && !movie_load(&script, movie)) {
      fprintf(stderr, "sdl-input: cannot read %s\n", movie);
      exit(3);
    }
  }
  if (hw_frame != last_frame) {
    last_frame = hw_frame;
    script_frame(hw_frame);
    if (quit && hw_frame == QUIT_FRAME) push_quit();
  }
  return __real_SDL_PollEvent(event);
}

void __wrap_plat_pace_frame(void)
{
}
