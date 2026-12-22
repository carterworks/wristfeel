#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "movie.h"
#include "platform.h"
#include "run.h"

#include <SDL.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

enum {
  PORT_A_DATA = 0xA10003,
  PORT_A_CTRL = 0xA10009,
  PORT_B_DATA = 0xA10005,
  PORT_B_CTRL = 0xA1000B,
  IDLE_HIGH = 0x3F,
  IDLE_LOW = 0x33,
  STICK_EDGE = 13107,
};

struct port_value {
  unsigned char high, low;
};

static const struct port_value idle = {IDLE_HIGH, IDLE_LOW};
static const struct port_value pressed_up = {0x3E, 0x32};
static const struct port_value pressed_down = {0x3D, 0x31};
static const struct port_value pressed_left = {0x3B, 0x33};
static const struct port_value pressed_right = {0x37, 0x33};
static const struct port_value pressed_a = {0x3F, 0x23};
static const struct port_value pressed_b = {0x2F, 0x33};
static const struct port_value pressed_c = {0x1F, 0x33};
static const struct port_value pressed_start = {0x3F, 0x13};
static const struct port_value pressed_up_left = {0x3A, 0x32};
static const struct port_value pressed_up_right = {0x36, 0x32};
static const struct port_value pressed_right_b = {0x27, 0x33};

struct button_case {
  const char *pad_name, *genesis_name;
  SDL_GameControllerButton button;
  const struct port_value *expect;
};

static const struct button_case mapped_buttons[] = {
    {"dpad-up", "UP", SDL_CONTROLLER_BUTTON_DPAD_UP, &pressed_up},
    {"dpad-down", "DOWN", SDL_CONTROLLER_BUTTON_DPAD_DOWN, &pressed_down},
    {"dpad-left", "LEFT", SDL_CONTROLLER_BUTTON_DPAD_LEFT, &pressed_left},
    {"dpad-right", "RIGHT", SDL_CONTROLLER_BUTTON_DPAD_RIGHT, &pressed_right},
    {"X", "A", SDL_CONTROLLER_BUTTON_X, &pressed_a},
    {"A", "B", SDL_CONTROLLER_BUTTON_A, &pressed_b},
    {"B", "C", SDL_CONTROLLER_BUTTON_B, &pressed_c},
    {"Start", "START", SDL_CONTROLLER_BUTTON_START, &pressed_start},
    {"Y", "-", SDL_CONTROLLER_BUTTON_Y, &idle},
    {"Back", "-", SDL_CONTROLLER_BUTTON_BACK, &idle},
    {"Guide", "-", SDL_CONTROLLER_BUTTON_GUIDE, &idle},
    {"LeftShoulder", "-", SDL_CONTROLLER_BUTTON_LEFTSHOULDER, &idle},
    {"RightShoulder", "-", SDL_CONTROLLER_BUTTON_RIGHTSHOULDER, &idle},
};

struct stick_case {
  const char *name;
  SDL_GameControllerAxis axis_x_or_y;
  Sint16 value;
  const struct port_value *expect;
};

static const struct stick_case stick_cases[] = {
    {"left-x -32768", SDL_CONTROLLER_AXIS_LEFTX, -32768, &pressed_left},
    {"left-x +32767", SDL_CONTROLLER_AXIS_LEFTX, 32767, &pressed_right},
    {"left-y -32768", SDL_CONTROLLER_AXIS_LEFTY, -32768, &pressed_up},
    {"left-y +32767", SDL_CONTROLLER_AXIS_LEFTY, 32767, &pressed_down},
    {"left-x -13106 (dead zone)", SDL_CONTROLLER_AXIS_LEFTX, -(STICK_EDGE - 1), &idle},
    {"left-x +13106 (dead zone)", SDL_CONTROLLER_AXIS_LEFTX, STICK_EDGE - 1, &idle},
    {"left-y -13106 (dead zone)", SDL_CONTROLLER_AXIS_LEFTY, -(STICK_EDGE - 1), &idle},
    {"left-y +13106 (dead zone)", SDL_CONTROLLER_AXIS_LEFTY, STICK_EDGE - 1, &idle},
    {"left-x -13107 (edge)", SDL_CONTROLLER_AXIS_LEFTX, -STICK_EDGE, &pressed_left},
    {"left-x +13107 (edge)", SDL_CONTROLLER_AXIS_LEFTX, STICK_EDGE, &pressed_right},
    {"right-x -32768 (not mapped)", SDL_CONTROLLER_AXIS_RIGHTX, -32768, &idle},
    {"right-y +32767 (not mapped)", SDL_CONTROLLER_AXIS_RIGHTY, 32767, &idle},
};

struct pad {
  const char *name;
  int device_index;
  SDL_Joystick *joystick;
};

static unsigned cases, failures;
static int log_fd = -1;
static off_t log_read;
static char lines[8192];

static void result(const char *name, int ok, const char *details)
{
  cases++;
  if (ok) {
    printf("case %s: ok%s%s\n", name, details && *details ? " - " : "", details ? details : "");
    return;
  }
  failures++;
  printf("case %s: NOT OK %s\n", name, details ? details : "");
}

static const char *new_stderr_lines(void)
{
  ssize_t n = pread(log_fd, lines, sizeof lines - 1, log_read);

  if (n < 0) n = 0;
  lines[n] = 0;
  log_read += n;
  return lines;
}

static int count_lines_with(const char *text, const char *needle)
{
  int count = 0;

  for (const char *p = text; (p = strstr(p, needle)); p += strlen(needle)) count++;
  return count;
}

static void advance_frame(void)
{
  unsigned target = hw_frame + 1;

  while (hw_frame < target) {
    g_cpu.cycles += MCLK_PER_LINE;
    hw_sync(&g_cpu);
  }
}

static void advance_frames(int n)
{
  for (int i = 0; i < n; i++) advance_frame();
}

void __wrap_plat_pace_frame(void) {}

static int fullscreen_toggles;

int __real_SDL_SetWindowFullscreen(SDL_Window *window, Uint32 flags);

int __wrap_SDL_SetWindowFullscreen(SDL_Window *window, Uint32 flags)
{
  fullscreen_toggles++;
  return __real_SDL_SetWindowFullscreen(window, flags);
}

static const char switch_line[] =
    "ristar: controller in use, keyboard game keys ignored (--keyboard-too to keep both)\n";

struct game_key {
  const char *name;
  SDL_Keycode sym;
  SDL_Scancode scancode;
};

static const struct game_key game_keys[] = {
    {"Up", SDLK_UP, SDL_SCANCODE_UP},
    {"Down", SDLK_DOWN, SDL_SCANCODE_DOWN},
    {"Left", SDLK_LEFT, SDL_SCANCODE_LEFT},
    {"Right", SDLK_RIGHT, SDL_SCANCODE_RIGHT},
    {"A", SDLK_a, SDL_SCANCODE_A},
    {"Z", SDLK_z, SDL_SCANCODE_Z},
    {"S", SDLK_s, SDL_SCANCODE_S},
    {"X", SDLK_x, SDL_SCANCODE_X},
    {"D", SDLK_d, SDL_SCANCODE_D},
    {"C", SDLK_c, SDL_SCANCODE_C},
    {"Return", SDLK_RETURN, SDL_SCANCODE_RETURN},
};

static const struct game_key key_right = {"Right", SDLK_RIGHT, SDL_SCANCODE_RIGHT};
static const struct game_key key_return = {"Return", SDLK_RETURN, SDL_SCANCODE_RETURN};

static void push_key(const struct game_key *key, int down, Uint16 mod)
{
  SDL_Event e;

  SDL_zero(e);
  e.type = down ? SDL_KEYDOWN : SDL_KEYUP;
  e.key.state = down ? SDL_PRESSED : SDL_RELEASED;
  e.key.keysym.sym = key->sym;
  e.key.keysym.scancode = key->scancode;
  e.key.keysym.mod = mod;
  SDL_PushEvent(&e);
}

static struct port_value read_port(uint32_t data, uint32_t ctrl)
{
  struct port_value v;

  wr8(ctrl, 0x40);
  wr8(data, 0x40);
  v.high = rd8(data) & 0x3F;
  wr8(data, 0x00);
  v.low = rd8(data) & 0x3F;
  wr8(data, 0x40);
  return v;
}

static int port_a_is(const struct port_value *want, char *details, size_t size)
{
  struct port_value got = read_port(PORT_A_DATA, PORT_A_CTRL);

  snprintf(details, size, "port A th=1:0x%02X th=0:0x%02X, expected 0x%02X 0x%02X", got.high,
           got.low, want->high, want->low);
  return got.high == want->high && got.low == want->low;
}

static int port_b_idle(void)
{
  struct port_value got = read_port(PORT_B_DATA, PORT_B_CTRL);

  return got.high == IDLE_HIGH && got.low == IDLE_LOW;
}

static void attach(struct pad *pad, const char *name, int mapped)
{
  SDL_VirtualJoystickDesc desc;

  SDL_zero(desc);
  desc.version = SDL_VIRTUAL_JOYSTICK_DESC_VERSION;
  desc.name = name;
  if (mapped) {
    desc.type = SDL_JOYSTICK_TYPE_GAMECONTROLLER;
    desc.nbuttons = SDL_CONTROLLER_BUTTON_MAX;
    desc.naxes = SDL_CONTROLLER_AXIS_MAX;
    desc.button_mask = (1u << SDL_CONTROLLER_BUTTON_MAX) - 1;
    desc.axis_mask = (1u << SDL_CONTROLLER_AXIS_MAX) - 1;
  } else {
    desc.type = SDL_JOYSTICK_TYPE_UNKNOWN;
    desc.nbuttons = 12;
    desc.naxes = 2;
    desc.nhats = 1;
  }
  pad->name = name;
  pad->device_index = SDL_JoystickAttachVirtualEx(&desc);
  pad->joystick = pad->device_index >= 0 ? SDL_JoystickOpen(pad->device_index) : NULL;
  if (!pad->joystick) {
    printf("FAIL: sdl-controller cannot attach virtual joystick %s: %s\n", name, SDL_GetError());
    exit(1);
  }
}

static void detach(struct pad *pad)
{
  SDL_JoystickID id = SDL_JoystickInstanceID(pad->joystick);
  int count = SDL_NumJoysticks();

  SDL_JoystickClose(pad->joystick);
  pad->joystick = NULL;
  for (int i = 0; i < count; i++) {
    if (SDL_JoystickGetDeviceInstanceID(i) == id) {
      SDL_JoystickDetachVirtual(i);
      return;
    }
  }
  printf("FAIL: sdl-controller virtual joystick %s not found to detach\n", pad->name);
  exit(1);
}

static void set_button(struct pad *pad, int button, int down)
{
  SDL_JoystickSetVirtualButton(pad->joystick, button, (Uint8)down);
}

static void set_axis(struct pad *pad, int axis, Sint16 value)
{
  SDL_JoystickSetVirtualAxis(pad->joystick, axis, value);
}

static int start(const char *title)
{
  if (!plat_init(title, 1)) {
    printf("FAIL: sdl-controller plat_init failed\n");
    exit(1);
  }
  hw_reset();
  advance_frames(2);
  return 1;
}

static void expect_line(const char *name, const char *text, const char *needle)
{
  char details[512];
  int count = count_lines_with(text, needle);

  snprintf(details, sizeof details, "%s'%s' printed %d time(s); new stderr: %s",
           count == 1 ? "" : "expected once: ", needle, count, count == 1 ? "" : text);
  if (count == 1) snprintf(details, sizeof details, "%s", needle);
  result(name, count == 1, details);
}

static void check_press(const char *name, struct pad *pad, int button,
                        const struct port_value *expect)
{
  char details[256], label[128];
  int held, released;

  set_button(pad, button, 1);
  advance_frames(2);
  held = port_a_is(expect, details, sizeof details);
  set_button(pad, button, 0);
  advance_frames(2);
  released = port_a_is(&idle, label, sizeof label);
  if (!released) snprintf(details, sizeof details, "after release: %s", label);
  result(name, held && released, details);
}

static void phase_two_pads_at_start(void)
{
  struct pad one, two;
  char details[256];

  SDL_InitSubSystem(SDL_INIT_JOYSTICK);
  attach(&one, "Ristar Test Pad 1", 1);
  attach(&two, "Ristar Test Pad 2", 1);
  start("controller-two-at-start");
  expect_line("start-two-pads-line", new_stderr_lines(),
              "ristar: controller: Ristar Test Pad 1 (GameController mapping) is player 1; 1 more "
              "not used\n");
  set_button(&two, SDL_CONTROLLER_BUTTON_A, 1);
  advance_frames(2);
  result("start-two-pads-second-ignored",
         port_a_is(&idle, details, sizeof details) && port_b_idle(), details);
  set_button(&two, SDL_CONTROLLER_BUTTON_A, 0);
  check_press("start-two-pads-first-is-player-1", &one, SDL_CONTROLLER_BUTTON_A, &pressed_b);
  SDL_JoystickClose(one.joystick);
  SDL_JoystickClose(two.joystick);
  plat_shutdown();
  SDL_QuitSubSystem(SDL_INIT_JOYSTICK);
}

static void phase_joystick_only(void)
{
  struct pad stick;
  char details[256];
  int any = 0;

  SDL_InitSubSystem(SDL_INIT_JOYSTICK);
  attach(&stick, "Ristar Test Stick", 0);
  result("joystick-only-has-no-mapping", !SDL_IsGameController(stick.device_index),
         "SDL sees it as a joystick without a GameController mapping");
  start("controller-joystick-only");
  expect_line(
      "joystick-only-line", new_stderr_lines(),
      "ristar: no controller seen by SDL (keyboard only); 1 joystick(s) without a GameController "
      "mapping not used, first: Ristar Test Stick (SDL_GAMECONTROLLERCONFIG can map one)\n");
  for (int b = 0; b < 12; b++) set_button(&stick, b, 1);
  set_axis(&stick, 0, -32768);
  SDL_JoystickSetVirtualHat(stick.joystick, 0, SDL_HAT_UP);
  advance_frames(2);
  any = !port_a_is(&idle, details, sizeof details);
  result("joystick-only-not-used", !any, details);
  SDL_JoystickClose(stick.joystick);
  plat_shutdown();
  SDL_QuitSubSystem(SDL_INIT_JOYSTICK);
}

static void phase_hot_plug(void)
{
  struct pad one, two;
  char details[256];
  const char *text;

  start("controller-hot-plug");
  expect_line("start-none-line", new_stderr_lines(),
              "ristar: no controller seen by SDL (keyboard only)\n");

  attach(&one, "Ristar Test Pad 1", 1);
  advance_frames(2);
  expect_line(
      "attach-after-start-line", new_stderr_lines(),
      "ristar: hot-plug: controller: Ristar Test Pad 1 (GameController mapping) is player 1\n");

  for (unsigned i = 0; i < sizeof mapped_buttons / sizeof mapped_buttons[0]; i++) {
    char name[96];
    snprintf(name, sizeof name, "button-%s-is-%s", mapped_buttons[i].pad_name,
             mapped_buttons[i].genesis_name);
    check_press(name, &one, mapped_buttons[i].button, mapped_buttons[i].expect);
  }
  for (unsigned i = 0; i < sizeof stick_cases / sizeof stick_cases[0]; i++) {
    char name[96];
    int ok;

    set_axis(&one, stick_cases[i].axis_x_or_y, stick_cases[i].value);
    advance_frames(2);
    ok = port_a_is(stick_cases[i].expect, details, sizeof details);
    set_axis(&one, stick_cases[i].axis_x_or_y, 0);
    advance_frames(2);
    ok &= port_a_is(&idle, name, sizeof name);
    snprintf(name, sizeof name, "stick %s", stick_cases[i].name);
    result(name, ok, details);
  }
  set_axis(&one, SDL_CONTROLLER_AXIS_LEFTX, -20000);
  set_axis(&one, SDL_CONTROLLER_AXIS_LEFTY, -20000);
  advance_frames(2);
  result("stick diagonal up-left", port_a_is(&pressed_up_left, details, sizeof details), details);
  set_axis(&one, SDL_CONTROLLER_AXIS_LEFTX, 0);
  set_axis(&one, SDL_CONTROLLER_AXIS_LEFTY, 0);
  advance_frames(2);
  new_stderr_lines();

  set_button(&one, SDL_CONTROLLER_BUTTON_A, 1);
  advance_frames(2);
  port_a_is(&pressed_b, details, sizeof details);
  detach(&one);
  advance_frames(2);
  result("detach-while-held-releases", port_a_is(&idle, details, sizeof details), details);
  expect_line("detach-line", new_stderr_lines(),
              "ristar: hot-plug: no controller seen by SDL (keyboard only)\n");

  attach(&one, "Ristar Test Pad 1", 1);
  advance_frames(2);
  expect_line(
      "reattach-line", new_stderr_lines(),
      "ristar: hot-plug: controller: Ristar Test Pad 1 (GameController mapping) is player 1\n");
  check_press("reattach-works", &one, SDL_CONTROLLER_BUTTON_START, &pressed_start);

  attach(&two, "Ristar Test Pad 2", 1);
  advance_frames(2);
  expect_line("second-pad-line", new_stderr_lines(),
              "ristar: hot-plug: controller: Ristar Test Pad 1 (GameController mapping) is player "
              "1; 1 more not used\n");
  set_button(&two, SDL_CONTROLLER_BUTTON_X, 1);
  advance_frames(2);
  result("second-pad-ignored", port_a_is(&idle, details, sizeof details) && port_b_idle(), details);
  set_button(&two, SDL_CONTROLLER_BUTTON_X, 0);
  advance_frames(2);
  check_press("first-pad-still-player-1", &one, SDL_CONTROLLER_BUTTON_X, &pressed_a);

  detach(&one);
  advance_frames(2);
  text = new_stderr_lines();
  expect_line(
      "first-detached-second-takes-over-line", text,
      "ristar: hot-plug: controller: Ristar Test Pad 2 (GameController mapping) is player 1\n");
  check_press("second-pad-now-player-1", &two, SDL_CONTROLLER_BUTTON_B, &pressed_c);

  {
    SDL_Event e;
    SDL_zero(e);
    e.type = SDL_KEYDOWN;
    e.key.keysym.sym = SDLK_RIGHT;
    e.key.keysym.scancode = SDL_SCANCODE_RIGHT;
    SDL_PushEvent(&e);
    set_button(&two, SDL_CONTROLLER_BUTTON_DPAD_UP, 1);
    advance_frames(2);
    result("keyboard-ignored-next-to-pad", port_a_is(&pressed_up, details, sizeof details),
           details);
    set_button(&two, SDL_CONTROLLER_BUTTON_DPAD_UP, 0);
    e.type = SDL_KEYUP;
    SDL_PushEvent(&e);
    advance_frames(2);
  }

  detach(&two);
  advance_frames(2);
  expect_line("last-detach-line", new_stderr_lines(),
              "ristar: hot-plug: no controller seen by SDL (keyboard only)\n");
  plat_shutdown();
}

static void restart(const char *title, int keyboard_too)
{
  plat_shutdown();
  plat_keep_keyboard(keyboard_too);
  start(title);
}

static void phase_controller_takes_over(void)
{
  struct pad pad;
  char details[512], label[128];
  const char *text;
  int ok;

  plat_keep_keyboard(0);
  start("controller-takes-over");
  new_stderr_lines();

  push_key(&key_right, 1, KMOD_NONE);
  advance_frames(2);
  result("keyboard-works-before-any-pad", port_a_is(&pressed_right, details, sizeof details),
         details);
  push_key(&key_right, 0, KMOD_NONE);
  advance_frames(2);

  attach(&pad, "Ristar Test Pad 1", 1);
  advance_frames(2);
  new_stderr_lines();
  push_key(&key_return, 1, KMOD_NONE);
  advance_frames(2);
  ok = port_a_is(&pressed_start, details, sizeof details);
  push_key(&key_return, 0, KMOD_NONE);
  advance_frames(2);
  result("keyboard-works-with-an-idle-pad-attached", ok, details);

  set_axis(&pad, SDL_CONTROLLER_AXIS_LEFTX, STICK_EDGE - 1);
  set_axis(&pad, SDL_CONTROLLER_AXIS_LEFTY, -(STICK_EDGE - 1));
  set_axis(&pad, SDL_CONTROLLER_AXIS_RIGHTX, -(STICK_EDGE - 1));
  set_axis(&pad, SDL_CONTROLLER_AXIS_RIGHTY, STICK_EDGE - 1);
  advance_frames(4);
  push_key(&key_right, 1, KMOD_NONE);
  advance_frames(2);
  ok = port_a_is(&pressed_right, details, sizeof details);
  text = new_stderr_lines();
  ok &= count_lines_with(text, switch_line) == 0;
  result("stick-noise-in-dead-zone-does-not-switch", ok,
         ok ? "sticks at 13106 on both axes: no switch line, keyboard Right still reaches the game"
            : text);
  for (int axis = 0; axis < 4; axis++) set_axis(&pad, axis, 0);

  set_button(&pad, SDL_CONTROLLER_BUTTON_A, 1);
  advance_frames(2);
  text = new_stderr_lines();
  expect_line("first-pad-input-prints-switch-line", text, switch_line);
  result("key-held-across-switch-is-released", port_a_is(&pressed_b, details, sizeof details),
         details);
  set_button(&pad, SDL_CONTROLLER_BUTTON_A, 0);
  advance_frames(2);
  push_key(&key_right, 0, KMOD_NONE);
  advance_frames(2);
  result("released-key-stays-released", port_a_is(&idle, details, sizeof details), details);

  ok = 1;
  details[0] = 0;
  for (unsigned i = 0; i < sizeof game_keys / sizeof game_keys[0]; i++) {
    push_key(&game_keys[i], 1, KMOD_NONE);
    advance_frames(2);
    if (!port_a_is(&idle, label, sizeof label)) {
      ok = 0;
      snprintf(details, sizeof details, "%s reached the game: %s", game_keys[i].name, label);
    }
    push_key(&game_keys[i], 0, KMOD_NONE);
    advance_frames(2);
  }
  result("mapped-keys-ignored-after-switch", ok,
         ok ? "all 11 game keys leave port A idle" : details);

  push_key(&key_return, 1, KMOD_NONE);
  advance_frames(2);
  {
    int start_bit = (plat_poll_pad(0) & PAD_START) != 0;
    int port_idle = port_a_is(&idle, label, sizeof label);

    snprintf(details, sizeof details, "Start bit in the pad state: %d; %s", start_bit, label);
    ok = !start_bit && port_idle;
  }
  push_key(&key_return, 0, KMOD_NONE);
  advance_frames(2);
  result("return-does-not-pause-after-switch", ok, details);

  check_press("pad-still-works-after-switch", &pad, SDL_CONTROLLER_BUTTON_START, &pressed_start);
  set_axis(&pad, SDL_CONTROLLER_AXIS_LEFTX, 32767);
  advance_frames(2);
  set_axis(&pad, SDL_CONTROLLER_AXIS_LEFTX, 0);
  advance_frames(2);
  result("switch-line-printed-once", count_lines_with(new_stderr_lines(), switch_line) == 0,
         "no second line after more pad input");

  fullscreen_toggles = 0;
  push_key(&(struct game_key){"F11", SDLK_F11, SDL_SCANCODE_F11}, 1, KMOD_NONE);
  advance_frames(2);
  push_key(&(struct game_key){"F11", SDLK_F11, SDL_SCANCODE_F11}, 0, KMOD_NONE);
  advance_frames(2);
  snprintf(details, sizeof details, "fullscreen toggled %d time(s)", fullscreen_toggles);
  result("f11-still-works-after-switch", fullscreen_toggles == 1, details);
  push_key(&key_return, 1, KMOD_LALT);
  advance_frames(2);
  ok = port_a_is(&idle, label, sizeof label);
  push_key(&key_return, 0, KMOD_LALT);
  advance_frames(2);
  snprintf(details, sizeof details, "fullscreen toggled %d time(s) in all; %s", fullscreen_toggles,
           label);
  result("alt-return-still-works-after-switch", fullscreen_toggles == 2 && ok, details);

  detach(&pad);
  advance_frames(2);
  new_stderr_lines();
  push_key(&key_right, 1, KMOD_NONE);
  advance_frames(2);
  result("keyboard-stays-ignored-after-unplug", port_a_is(&idle, details, sizeof details), details);
  push_key(&key_right, 0, KMOD_NONE);
  advance_frames(2);

  push_key(&(struct game_key){"Q", SDLK_q, SDL_SCANCODE_Q}, 1, KMOD_LCTRL);
  plat_poll_pad(0);
  snprintf(details, sizeof details, "quit requested: %d, reason: %s", plat_quit_requested(),
           plat_quit_reason() ? plat_quit_reason() : "(none)");
  result("ctrl-q-still-works-after-switch",
         plat_quit_requested() && plat_quit_reason() && !strcmp(plat_quit_reason(), "Ctrl+Q"),
         details);

  restart("controller-new-session", 0);
  new_stderr_lines();
  push_key(&key_right, 1, KMOD_NONE);
  advance_frames(2);
  result("next-session-starts-with-keyboard", port_a_is(&pressed_right, details, sizeof details),
         details);
  push_key(&key_right, 0, KMOD_NONE);
  advance_frames(2);

  restart("controller-keyboard-too", 1);
  attach(&pad, "Ristar Test Pad 1", 1);
  advance_frames(2);
  new_stderr_lines();
  push_key(&key_right, 1, KMOD_NONE);
  set_button(&pad, SDL_CONTROLLER_BUTTON_DPAD_UP, 1);
  advance_frames(2);
  ok = port_a_is(&pressed_up_right, details, sizeof details);
  set_button(&pad, SDL_CONTROLLER_BUTTON_DPAD_UP, 0);
  advance_frames(2);
  set_button(&pad, SDL_CONTROLLER_BUTTON_A, 1);
  advance_frames(2);
  ok &= port_a_is(&pressed_right_b, label, sizeof label);
  set_button(&pad, SDL_CONTROLLER_BUTTON_A, 0);
  push_key(&key_right, 0, KMOD_NONE);
  advance_frames(2);
  text = new_stderr_lines();
  ok &= count_lines_with(text, switch_line) == 0;
  result("keyboard-too-keeps-both", ok,
         ok ? "keyboard Right with pad Up, then pad A: both reach port A; no switch line"
            : details);
  push_key(&key_return, 1, KMOD_NONE);
  advance_frames(2);
  result("keyboard-too-return-still-start", port_a_is(&pressed_start, details, sizeof details),
         details);
  push_key(&key_return, 0, KMOD_NONE);
  advance_frames(2);
  detach(&pad);
  advance_frames(2);
  plat_keep_keyboard(0);
  plat_shutdown();
}

static const char steam_line_end[] =
    ": while Steam runs, its desktop layout may also type keys and open Steam's keyboard; "
    "adding ./play to Steam as a non-Steam game stops that\n";

static void steam_line_at_start(void)
{
  struct pad pad;
  char needle[256];

  SDL_InitSubSystem(SDL_INIT_JOYSTICK);
  attach(&pad, "Steam Controller", 1);
  start("controller-steam-at-start");
  snprintf(needle, sizeof needle, "ristar: Steam Controller%s", steam_line_end);
  expect_line("steam-controller-line-at-start", new_stderr_lines(), needle);
  SDL_JoystickClose(pad.joystick);
  plat_shutdown();
  SDL_QuitSubSystem(SDL_INIT_JOYSTICK);
}

static void expect_no_steam_line(const char *case_name, struct pad *pad, const char *pad_name)
{
  char details[256];
  int count;

  attach(pad, pad_name, 1);
  advance_frames(2);
  count = count_lines_with(new_stderr_lines(), "desktop layout");
  snprintf(details, sizeof details, "pad named '%s' plugged in: %d warning line(s)", pad_name,
           count);
  result(case_name, count == 0, details);
  detach(pad);
  advance_frames(2);
}

/* Every SDL start costs seconds in the namespace that hides the real devices,
   so all but the start-up case share one session. */
static void phase_steam_controller(void)
{
  struct pad pad;
  char needle[256];

  steam_line_at_start();

  start("controller-steam-hot-plug");
  new_stderr_lines();
  expect_no_steam_line("steam-virtual-gamepad-no-line", &pad, "Steam Virtual Gamepad");
  expect_no_steam_line("other-pad-no-steam-line", &pad, "Ristar Test Pad 1");
  attach(&pad, "Steam Deck", 1);
  advance_frames(2);
  snprintf(needle, sizeof needle, "ristar: Steam Deck%s", steam_line_end);
  expect_line("steam-deck-line-on-hot-plug", new_stderr_lines(), needle);
  detach(&pad);
  advance_frames(2);
  attach(&pad, "Steam Deck", 1);
  advance_frames(2);
  result("steam-line-once-per-session", count_lines_with(new_stderr_lines(), "desktop layout") == 0,
         "not repeated when the pad is plugged in again");
  detach(&pad);
  advance_frames(2);
  plat_shutdown();
}

int main(int argc, char **argv)
{
  int real_devices;

  if (argc != 2) {
    printf("usage: test_sdl_controller STDERR_LOG\n");
    return 2;
  }
  log_fd = open(argv[1], O_RDWR | O_CREAT | O_TRUNC, 0644);
  if (log_fd < 0 || dup2(log_fd, STDERR_FILENO) < 0) {
    printf("FAIL: sdl-controller cannot redirect stderr to %s\n", argv[1]);
    return 1;
  }
  setvbuf(stdout, NULL, _IOLBF, 0);
  if (SDL_InitSubSystem(SDL_INIT_JOYSTICK) != 0) {
    printf("FAIL: sdl-controller SDL joystick init failed: %s\n", SDL_GetError());
    return 1;
  }
  real_devices = SDL_NumJoysticks();
  SDL_QuitSubSystem(SDL_INIT_JOYSTICK);
  if (real_devices != 0) {
    printf("FAIL: sdl-controller SDL sees %d joystick(s) before any virtual one is attached; "
           "the test must run where no real device is visible\n",
           real_devices);
    return 1;
  }
  printf("controller: SDL sees no joystick before the test attaches its virtual ones\n");

  phase_two_pads_at_start();
  phase_joystick_only();
  phase_hot_plug();
  phase_controller_takes_over();
  phase_steam_controller();

  if (failures) {
    printf("FAIL: sdl-controller %u of %u cases failed\n", failures, cases);
    return 1;
  }
  printf("controller: %u cases\n", cases);
  return 0;
}
