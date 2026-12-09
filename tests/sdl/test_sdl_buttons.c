#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "platform.h"

#include <SDL.h>
#include <stdio.h>

enum {
  PORT_A_DATA = 0xA10003,
  PORT_A_CTRL = 0xA10009,
  PORT_B_DATA = 0xA10005,
  PORT_B_CTRL = 0xA1000B,
  IDLE_TH_HIGH = 0x3F,
  IDLE_TH_LOW = 0x33,
};

struct key_case {
  const char *key, *button;
  SDL_Keycode sym;
  unsigned char high, low;
};

static const struct key_case cases[] = {
  { "Up", "UP", SDLK_UP, 0x3E, 0x32 },
  { "Down", "DOWN", SDLK_DOWN, 0x3D, 0x31 },
  { "Left", "LEFT", SDLK_LEFT, 0x3B, 0x33 },
  { "Right", "RIGHT", SDLK_RIGHT, 0x37, 0x33 },
  { "a", "A", SDLK_a, 0x3F, 0x23 },
  { "z", "A", SDLK_z, 0x3F, 0x23 },
  { "s", "B", SDLK_s, 0x2F, 0x33 },
  { "x", "B", SDLK_x, 0x2F, 0x33 },
  { "d", "C", SDLK_d, 0x1F, 0x33 },
  { "c", "C", SDLK_c, 0x1F, 0x33 },
  { "Return", "START", SDLK_RETURN, 0x3F, 0x13 },
};

static unsigned failures;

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
  if (SDL_PushEvent(&e) < 0) {
    printf("NOT OK push-event SDL_PushEvent failed: %s\n", SDL_GetError());
    failures++;
  }
}

static void push_focus_lost(void)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = SDL_WINDOWEVENT;
  e.window.event = SDL_WINDOWEVENT_FOCUS_LOST;
  if (SDL_PushEvent(&e) < 0) {
    printf("NOT OK push-focus SDL_PushEvent failed: %s\n", SDL_GetError());
    failures++;
  }
}

static void advance_frame(void)
{
  unsigned target = hw_frame + 1;

  while (hw_frame < target) {
    g_cpu.cycles += MCLK_PER_LINE;
    hw_sync(&g_cpu);
  }
}

void __wrap_plat_pace_frame(void)
{
}

static void read_port(uint32_t data, uint32_t ctrl, unsigned *th_high, unsigned *th_low)
{
  wr8(ctrl, 0x40);
  wr8(data, 0x40);
  *th_high = rd8(data) & 0x3F;
  wr8(data, 0x00);
  *th_low = rd8(data) & 0x3F;
  wr8(data, 0x40);
}

static int port_is(uint32_t data, uint32_t ctrl, unsigned expected_high, unsigned expected_low)
{
  unsigned high, low;

  read_port(data, ctrl, &high, &low);
  return high == expected_high && low == expected_low;
}

int main(void)
{
  unsigned pressed_rows = 0;
  char name[64];
  char details[128];

  if (!plat_init("sdl-input-buttons", 1)) {
    printf("FAIL: sdl-input-buttons plat_init failed\n");
    return 1;
  }
  hw_reset();
  advance_frame();

  printf("port A data 0xA10003 control 0xA10009: keys %zu\n",
         sizeof cases / sizeof cases[0]);

  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    const struct key_case *k = &cases[i];
    int held = 1;
    int released = 1;

    push_key(k->sym, 1);
    advance_frame();
    for (int frame = 0; frame < 3; frame++) {
      held &= port_is(PORT_A_DATA, PORT_A_CTRL, k->high, k->low);
      advance_frame();
    }
    push_key(k->sym, 0);
    advance_frame();
    for (int frame = 0; frame < 2; frame++) {
      released &= port_is(PORT_A_DATA, PORT_A_CTRL, IDLE_TH_HIGH, IDLE_TH_LOW);
      advance_frame();
    }

    printf("key %-6s button %-5s pressed th=1:0x%02X th=0:0x%02X held=%d released=%d\n",
           k->key, k->button, k->high, k->low, held, released);
    snprintf(details, sizeof details, "%s pressed reads th=1:0x%02X th=0:0x%02X",
             k->key, k->high, k->low);
    snprintf(name, sizeof name, "hold-%s", k->key);
    step(name, held, details);
    snprintf(details, sizeof details, "%s released still reads a button", k->key);
    snprintf(name, sizeof name, "release-%s", k->key);
    step(name, released, details);
    pressed_rows++;
  }

  {
    int idle = port_is(PORT_B_DATA, PORT_B_CTRL, IDLE_TH_HIGH, IDLE_TH_LOW);

    printf("key -      button PAD2  port B th=1:0x3F th=0:0x33 (player 2 not mapped)\n");
    step("port-b-idle", idle, "port B is not idle");
  }

  {
    int held;

    push_key(SDLK_z, 1);
    advance_frame();
    push_key(SDLK_a, 1);
    advance_frame();
    push_key(SDLK_a, 0);
    advance_frame();
    held = port_is(PORT_A_DATA, PORT_A_CTRL, 0x3F, 0x23);
    printf("key z a   button A     release of a while z is held: held=%d\n", held);
    step("synonym-hold", held, "releasing a cleared PAD_A although z is still held");
    push_key(SDLK_z, 0);
    advance_frame();
    step("synonym-release", port_is(PORT_A_DATA, PORT_A_CTRL, IDLE_TH_HIGH, IDLE_TH_LOW),
         "PAD_A still set after both a and z were released");
  }

  {
    int cleared;

    push_key(SDLK_RIGHT, 1);
    advance_frame();
    push_focus_lost();
    advance_frame();
    cleared = port_is(PORT_A_DATA, PORT_A_CTRL, IDLE_TH_HIGH, IDLE_TH_LOW);
    printf("key Right button RIGHT focus lost while held: cleared=%d\n", cleared);
    step("focus-lost", cleared, "a held key stays pressed after the window lost focus");
    push_key(SDLK_RIGHT, 0);
    advance_frame();
  }

  plat_shutdown();

  if (failures) {
    printf("FAIL: sdl-input-buttons %u failed\n", failures);
    return 1;
  }
  printf("buttons: %u keys checked\n", pressed_rows);
  return 0;
}
