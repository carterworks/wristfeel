#include "platform.h"
#include "movie.h"

#include <SDL.h>
#include <stdio.h>
#include <time.h>

enum { W = 320, H = 224 };

static int failures;

static int step(const char *name, int cond, const char *details)
{
  if (cond) {
    printf("ok %s\n", name);
    return 0;
  }
  printf("NOT OK %s %s\n", name, details);
  failures++;
  return 1;
}

static void push_key(SDL_Keycode sym, int down)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = down ? SDL_KEYDOWN : SDL_KEYUP;
  e.key.state = down ? SDL_PRESSED : SDL_RELEASED;
  e.key.repeat = 0;
  e.key.keysym.sym = sym;
  e.key.keysym.scancode = SDL_GetScancodeFromKey(sym);
  SDL_PushEvent(&e);
}

static uint32_t pixels[W * H];

static void fill_pattern(unsigned seed)
{
  for (int y = 0; y < H; y++)
    for (int x = 0; x < W; x++)
      pixels[y * W + x] = ((uint32_t)(x * 255 / (W - 1)) << 16) |
                          ((uint32_t)(y * 255 / (H - 1)) << 8) |
                          ((uint32_t)((x ^ y ^ seed) & 0xFF));
  plat_present(pixels, W, H);
}

static double elapsed_ms(struct timespec a, struct timespec b)
{
  return (double)(b.tv_sec - a.tv_sec) * 1000.0 +
         (double)(b.tv_nsec - a.tv_nsec) / 1000000.0;
}

int main(void)
{
  static const int16_t silence[800 * 2];
  unsigned pad;
  struct timespec t0, t1;
  double ms;

  step("init", plat_init("test", 2) == 1, "plat_init returned 0");

  for (unsigned i = 0; i < 5; i++) fill_pattern(i);
  fill_pattern(99);
  for (unsigned i = 0; i < 2; i++) plat_present(pixels, 256, H);
  step("present", 1, "");

  push_key(SDLK_RETURN, 1);
  push_key(SDLK_LEFT, 1);
  push_key(SDLK_s, 1);
  pad = plat_poll_pad(0);
  step("keyboard pad", pad == (unsigned)(PAD_START | PAD_LEFT | PAD_B),
       "unexpected button mask");

  push_key(SDLK_RETURN, 0);
  pad = plat_poll_pad(0);
  step("key release", (pad & PAD_START) == 0 && (pad & PAD_LEFT) && (pad & PAD_B),
       "PAD_START did not clear");

  step("player 1", plat_poll_pad(1) == 0, "player 1 pad is not empty");

  plat_audio_submit(silence, 800);
  step("audio submit", 1, "");

  clock_gettime(CLOCK_MONOTONIC, &t0);
  for (int i = 0; i < 6; i++) plat_pace_frame();
  clock_gettime(CLOCK_MONOTONIC, &t1);
  ms = elapsed_ms(t0, t1);
  step("pacing", ms >= 60.0 && ms <= 250.0, "elapsed outside 60..250 ms");

  {
    SDL_Event quit;

    SDL_zero(quit);
    quit.type = SDL_QUIT;
    SDL_PushEvent(&quit);
  }
  plat_poll_pad(0);
  step("quit", plat_quit_requested() == 1, "quit request not seen");

  plat_shutdown();
  step("shutdown", 1, "");

  if (failures) {
    printf("FAIL: check-backend-sdl %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-backend-sdl\n");
  return 0;
}
