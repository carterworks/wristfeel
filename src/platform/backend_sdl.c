#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include "platform.h"
#include "audio.h"
#include "hw.h"
#include "movie.h"
#include "run.h"

#include <SDL.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/prctl.h>
#endif

const int plat_test_configurations = 0;
const int plat_interactive = 1;

enum {
  LOGICAL_W = 320,
  LOGICAL_H = 224,
  AUDIO_FREQ = AUDIO_OUTPUT_RATE,
  AUDIO_CHANNELS = 2,
  AUDIO_BYTES_PER_FRAME = AUDIO_CHANNELS * (int)sizeof(int16_t),
  AUDIO_DEVICE_FRAMES = 1024,
  AUDIO_TARGET_FRAMES = 3 * AUDIO_DEVICE_FRAMES,
  AUDIO_MAX_QUEUED_FRAMES = AUDIO_FREQ / 4,
  AUDIO_PROBE_DEADLINE_MS = 3000,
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

struct pad_binding {
  SDL_GameControllerButton button;
  unsigned pad;
};

static const struct pad_binding pad_bindings[] = {
  { SDL_CONTROLLER_BUTTON_DPAD_UP, PAD_UP },     { SDL_CONTROLLER_BUTTON_DPAD_DOWN, PAD_DOWN },
  { SDL_CONTROLLER_BUTTON_DPAD_LEFT, PAD_LEFT }, { SDL_CONTROLLER_BUTTON_DPAD_RIGHT, PAD_RIGHT },
  { SDL_CONTROLLER_BUTTON_X, PAD_A },            { SDL_CONTROLLER_BUTTON_A, PAD_B },
  { SDL_CONTROLLER_BUTTON_B, PAD_C },            { SDL_CONTROLLER_BUTTON_START, PAD_START },
};

static SDL_Window *window;
static SDL_Renderer *renderer;
static SDL_Texture *texture;
static SDL_GameController *controller;
static SDL_JoystickID controller_id = -1;
static char controller_report[256];
static SDL_AudioDeviceID audio_device;
static const char *quit_reason;
static uint8_t key_down[SDL_NUM_SCANCODES];
static unsigned key_buttons;
static uint64_t pace_freq;
static double pace_frame_ticks;
static double pace_queue_level = AUDIO_TARGET_FRAMES;
static uint64_t pace_next;
static int keyboard_too, keyboard_ignored, steam_line_printed;
static int audio_filled_once;
static int audio_probe_entry_offered;
static struct plat_frame_notes notes;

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

static void request_quit(const char *reason)
{
  if (!quit_reason) quit_reason = reason;
}

static double elapsed_ms(uint64_t started)
{
  return (double)(SDL_GetPerformanceCounter() - started) * 1000.0 / (double)SDL_GetPerformanceFrequency();
}

static void choose_controller(void)
{
  int count;

  if (controller && SDL_GameControllerGetAttached(controller)) return;
  if (controller) {
    SDL_GameControllerClose(controller);
    controller = NULL;
    controller_id = -1;
  }
  count = SDL_NumJoysticks();
  for (int i = 0; i < count && !controller; i++) {
    if (!SDL_IsGameController(i)) continue;
    controller = SDL_GameControllerOpen(i);
    if (controller) controller_id = SDL_JoystickInstanceID(SDL_GameControllerGetJoystick(controller));
  }
}

/* Keyboards and mice can show up as joysticks without a mapping (a wireless
   keyboard's system-control interface does), so an unmapped joystick is only
   mentioned, never called the controller. */
static void describe_controllers(char *text, size_t size)
{
  int count = SDL_NumJoysticks();
  int others = 0, unmapped = 0, first_unmapped = -1;
  const char *name;

  for (int i = 0; i < count; i++) {
    if (!SDL_IsGameController(i)) {
      if (first_unmapped < 0) first_unmapped = i;
      unmapped++;
    } else if (SDL_JoystickGetDeviceInstanceID(i) != controller_id) {
      others++;
    }
  }
  if (controller) {
    name = SDL_JoystickName(SDL_GameControllerGetJoystick(controller));
    if (others)
      snprintf(text, size, "controller: %s (GameController mapping) is player 1; %d more not used",
               name ? name : "(no name)", others);
    else
      snprintf(text, size, "controller: %s (GameController mapping) is player 1", name ? name : "(no name)");
    return;
  }
  if (!unmapped) {
    snprintf(text, size, "no controller seen by SDL (keyboard only)");
    return;
  }
  name = SDL_JoystickNameForIndex(first_unmapped);
  snprintf(text, size,
           "no controller seen by SDL (keyboard only); %d joystick(s) without a GameController mapping "
           "not used, first: %s (SDL_GAMECONTROLLERCONFIG can map one)",
           unmapped, name ? name : "(no name)");
}

/* The names SDL's HIDAPI driver gives Valve's own pads. Steam's virtual pad
   ("Steam Virtual Gamepad") is left out on purpose: SDL sees it only while
   Steam applies a game configuration, which is the remedy, not the problem. */
static int is_steam_pad(const char *name)
{
  static const char *const steam_names[] = { "Steam Controller", "Steam Deck" };

  for (unsigned i = 0; name && i < sizeof steam_names / sizeof steam_names[0]; i++)
    if (!strncmp(name, steam_names[i], strlen(steam_names[i]))) return 1;
  return 0;
}

static void report_steam_pad(void)
{
  const char *name;

  if (!controller || steam_line_printed) return;
  name = SDL_JoystickName(SDL_GameControllerGetJoystick(controller));
  if (!is_steam_pad(name)) return;
  steam_line_printed = 1;
  fprintf(stderr, "ristar: %s: while Steam runs, its desktop layout may also type keys and open Steam's "
                  "keyboard; the remedy is in docs/notes/play.md, \"Steam controllers\"\n", name);
}

/* SDL also queues an added event for every device present at start-up, so a
   line is printed only when the description changes. */
static void report_controllers(const char *prefix)
{
  char text[sizeof controller_report];

  describe_controllers(text, sizeof text);
  if (!strcmp(text, controller_report)) return;
  memcpy(controller_report, text, sizeof controller_report);
  fprintf(stderr, "ristar: %s%s\n", prefix, text);
  report_steam_pad();
}

static void pump_events(void)
{
  SDL_Event e;
  uint64_t started = SDL_GetPerformanceCounter();

  while (SDL_PollEvent(&e)) {
    notes.events++;
    switch (e.type) {
      case SDL_QUIT:
        request_quit("the desktop asked the game to quit (SDL_QUIT)");
        break;
      case SDL_WINDOWEVENT:
        if (e.window.event == SDL_WINDOWEVENT_CLOSE) request_quit("window closed");
        else if (e.window.event == SDL_WINDOWEVENT_FOCUS_LOST) release_all_keys();
        break;
      case SDL_JOYDEVICEADDED:
      case SDL_JOYDEVICEREMOVED:
      case SDL_CONTROLLERDEVICEADDED:
      case SDL_CONTROLLERDEVICEREMOVED:
        choose_controller();
        report_controllers("hot-plug: ");
        break;
      case SDL_KEYDOWN:
        if (e.key.repeat) break;
        if (e.key.keysym.sym == SDLK_q && (e.key.keysym.mod & KMOD_CTRL)) {
          request_quit("Ctrl+Q");
          break;
        }
        if (e.key.keysym.sym == SDLK_F11 ||
            (e.key.keysym.sym == SDLK_RETURN && (e.key.keysym.mod & KMOD_ALT))) {
          toggle_fullscreen();
          break;
        }
        if (!keyboard_ignored && key_button_mask(e.key.keysym.sym))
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
  notes.events_ms += elapsed_ms(started);
}

/* One line; ./play keys on "audio unavailable: " and shows what follows. */
static void report_sound_off_driver(const char *driver, const char *why)
{
  const char *asked = getenv("SDL_AUDIODRIVER");

  if (asked && *asked)
    fprintf(stderr, "ristar: audio unavailable: audio driver '%s' (SDL_AUDIODRIVER) failed: %s; "
                    "sound is off, video only\n", asked, why);
  else if (driver && *driver)
    fprintf(stderr, "ristar: audio unavailable: audio driver '%s' failed: %s; sound is off, video only\n",
            driver, why);
  else
    fprintf(stderr, "ristar: audio unavailable: no audio driver could start: %s; sound is off, video only\n",
            why);
}

static void report_sound_off(const char *why)
{
  report_sound_off_driver(SDL_GetCurrentAudioDriver(), why);
}

static void fill_audio_want(SDL_AudioSpec *want)
{
  SDL_zero(*want);
  want->freq = AUDIO_FREQ;
  want->format = AUDIO_S16SYS;
  want->channels = AUDIO_CHANNELS;
  want->samples = AUDIO_DEVICE_FRAMES;
}

#ifdef __linux__
enum probe_answer { ANSWER_NONE, ANSWER_OK, ANSWER_NODRIVER, ANSWER_FAIL, ANSWER_NOEXEC };

static int64_t mono_ms(void)
{
  struct timespec now;

  clock_gettime(CLOCK_MONOTONIC, &now);
  return (int64_t)now.tv_sec * 1000 + (int64_t)now.tv_nsec / 1000000;
}

static void sleep_ms_step(int ms)
{
  struct timespec delay = { .tv_sec = 0, .tv_nsec = (long)ms * 1000000L };

  while (nanosleep(&delay, &delay) != 0 && errno == EINTR) {
  }
}

static size_t probe_error_length(const char *error)
{
  size_t length = 0;

  if (error)
    while (error[length] && error[length] != '\n' && length < 300) length++;
  return length;
}

static int probe_write_line(int fd, const char *prefix, const char *detail, size_t detail_length)
{
  char line[512];
  size_t prefix_length = strlen(prefix);
  size_t room = sizeof line - 1 - prefix_length;
  size_t length;

  if (detail_length > room) detail_length = room;
  memcpy(line, prefix, prefix_length);
  if (detail_length) memcpy(line + prefix_length, detail, detail_length);
  length = prefix_length + detail_length;
  line[length++] = '\n';
  return write(fd, line, length) == (ssize_t)length;
}

static int parse_decimal_pid(const char *text, long *out)
{
  long value = 0;

  if (!text || !*text) return 0;
  for (const char *p = text; *p; p++) {
    if (*p < '0' || *p > '9') return 0;
    if (value > 214748364L) return 0;
    value = value * 10 + (*p - '0');
  }
  if (value > 2147483647L) return 0;
  *out = value;
  return 1;
}

static int audio_probe_requested(int argc, char **argv)
{
  struct stat status;
  long parent;

  if (argc != 4) return 0;
  if (strcmp(argv[1], "--internal-audio-probe")) return 0;
  if (strcmp(argv[2], "3")) return 0;
  if (!parse_decimal_pid(argv[3], &parent)) return 0;
  if (parent != (long)getppid()) return 0;
  if (fstat(3, &status) != 0 || !S_ISFIFO(status.st_mode)) return 0;
  return 1;
}

static void probe_process(long parent_pid)
{
  SDL_AudioSpec want, have;
  const char *driver, *error;
  sigset_t empty;

  sigemptyset(&empty);
  sigprocmask(SIG_SETMASK, &empty, NULL);
  prctl(PR_SET_PDEATHSIG, SIGKILL);
  if ((long)getppid() != parent_pid) _exit(0);
  if (!probe_write_line(3, "probe", "", 0)) _exit(127);
  SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, "1");
  if (SDL_InitSubSystem(SDL_INIT_AUDIO) != 0) {
    error = SDL_GetError();
    probe_write_line(3, "nodriver ", error, probe_error_length(error));
    _exit(0);
  }
  driver = SDL_GetCurrentAudioDriver();
  probe_write_line(3, "init ", driver, driver ? strlen(driver) : 0);
  fill_audio_want(&want);
  SDL_zero(have);
  if (SDL_OpenAudioDevice(NULL, 0, &want, &have, 0) == 0) {
    error = SDL_GetError();
    probe_write_line(3, "fail ", error, probe_error_length(error));
  } else {
    probe_write_line(3, "ok", "", 0);
  }
  _exit(0);
}

static int reap_probe(pid_t pid, int *status_out)
{
  int64_t deadline = mono_ms() + 100;

  for (;;) {
    int status;
    pid_t result = waitpid(pid, &status, WNOHANG);

    if (result == pid) {
      if (status_out) *status_out = status;
      return 1;
    }
    if (result < 0 && errno == ECHILD) return 0;
    if (result < 0 && errno != EINTR) return 0;
    if (mono_ms() >= deadline) return 0;
    sleep_ms_step(1);
  }
}

static void probe_take_lines(char *buffer, size_t *used, int *identity_seen, int *init_seen,
                             int *answer, char *driver, size_t driver_size, char *why, size_t why_size)
{
  char *newline;

  while ((newline = memchr(buffer, '\n', *used)) != NULL) {
    size_t line_length = (size_t)(newline - buffer);
    size_t rest;

    *newline = 0;
    if (!strcmp(buffer, "probe")) {
      *identity_seen = 1;
    } else if (!strncmp(buffer, "init ", 5)) {
      *init_seen = 1;
      snprintf(driver, driver_size, "%s", buffer + 5);
    } else if (!strcmp(buffer, "ok")) {
      *answer = ANSWER_OK;
    } else if (!strncmp(buffer, "nodriver", 8)) {
      *answer = ANSWER_NODRIVER;
      snprintf(why, why_size, "%s", buffer[8] == ' ' ? buffer + 9 : "");
    } else if (!strncmp(buffer, "fail ", 5)) {
      *answer = ANSWER_FAIL;
      snprintf(why, why_size, "%s", buffer + 5);
    } else if (!strcmp(buffer, "noexec")) {
      *answer = ANSWER_NOEXEC;
    }
    rest = *used - line_length - 1;
    memmove(buffer, newline + 1, rest);
    *used = rest;
    if (*answer != ANSWER_NONE) break;
  }
}

static int probe_deadline_wait_reap(pid_t pid, int64_t deadline)
{
  for (;;) {
    int status;
    pid_t result = waitpid(pid, &status, WNOHANG);

    if (result == pid || (result < 0 && errno == ECHILD)) return 1;
    if (mono_ms() >= deadline) return 0;
    sleep_ms_step(1);
  }
}

static int audio_probe_before_open(char *driver, size_t driver_size, char *why, size_t why_size)
{
  char exe_arg[32], option_arg[32], fd_arg[8], pid_arg[32];
  char *args[5];
  int pipe_fds[2];
  pid_t parent_pid, pid;
  int64_t deadline;
  int read_fd;
  char buffer[1024];
  size_t used = 0;
  int answer = ANSWER_NONE;
  int identity_seen = 0, init_seen = 0, eof = 0, timed_out = 0;
  int probe_status = 0;
  sigset_t block_mask, saved_mask;

  driver[0] = 0;
  why[0] = 0;
  parent_pid = getpid();
  snprintf(exe_arg, sizeof exe_arg, "/proc/self/exe");
  snprintf(option_arg, sizeof option_arg, "--internal-audio-probe");
  snprintf(fd_arg, sizeof fd_arg, "3");
  snprintf(pid_arg, sizeof pid_arg, "%ld", (long)parent_pid);
  args[0] = exe_arg;
  args[1] = option_arg;
  args[2] = fd_arg;
  args[3] = pid_arg;
  args[4] = NULL;
  if (pipe2(pipe_fds, O_CLOEXEC) != 0) return 1;
  deadline = mono_ms() + AUDIO_PROBE_DEADLINE_MS;
  sigfillset(&block_mask);
  if (sigprocmask(SIG_BLOCK, &block_mask, &saved_mask) != 0) {
    close(pipe_fds[0]);
    close(pipe_fds[1]);
    return 1;
  }
  pid = fork();
  if (pid < 0) {
    sigprocmask(SIG_SETMASK, &saved_mask, NULL);
    close(pipe_fds[0]);
    close(pipe_fds[1]);
    return 1;
  }
  if (pid == 0) {
    int null_fd;

    prctl(PR_SET_PDEATHSIG, SIGKILL);
    if (getppid() != parent_pid) _exit(0);
    if (pipe_fds[1] != 3) {
      if (dup2(pipe_fds[1], 3) < 0) _exit(127);
    }
    fcntl(3, F_SETFD, 0);
    null_fd = open("/dev/null", O_RDWR);
    if (null_fd < 0) _exit(127);
    if (dup2(null_fd, STDIN_FILENO) < 0 || dup2(null_fd, STDOUT_FILENO) < 0 ||
        dup2(null_fd, STDERR_FILENO) < 0)
      _exit(127);
    if (close_range(4, ~0U, 0) != 0) {
      for (int fd = 4; fd < 1024; fd++) close(fd);
    }
    execv("/proc/self/exe", args);
    (void)!write(3, "noexec\n", 7);
    _exit(127);
  }
  sigprocmask(SIG_SETMASK, &saved_mask, NULL);
  close(pipe_fds[1]);
  read_fd = pipe_fds[0];
  for (;;) {
    int64_t now;
    struct pollfd pfd;
    int ready;
    ssize_t n;

    if (answer != ANSWER_NONE || eof) break;
    now = mono_ms();
    if (now >= deadline) {
      struct pollfd deadline_pfd;

      deadline_pfd.fd = read_fd;
      deadline_pfd.events = POLLIN;
      deadline_pfd.revents = 0;
      ready = poll(&deadline_pfd, 1, 0);
      if (ready < 0 && errno == EINTR) continue;
      if (ready > 0 && (deadline_pfd.revents & (POLLIN | POLLHUP | POLLERR))) {
        if (used >= sizeof buffer - 1) used = 0;
        n = read(read_fd, buffer + used, sizeof buffer - 1 - used);
        if (n < 0) {
          if (errno == EINTR) continue;
          eof = 1;
        } else if (n == 0) {
          eof = 1;
        } else {
          used += (size_t)n;
          buffer[used] = 0;
          probe_take_lines(buffer, &used, &identity_seen, &init_seen, &answer, driver, driver_size,
                           why, why_size);
        }
      }
      if (answer != ANSWER_NONE || eof) break;
      timed_out = 1;
      break;
    }
    pfd.fd = read_fd;
    pfd.events = POLLIN;
    pfd.revents = 0;
    ready = poll(&pfd, 1, (int)(deadline - now));
    if (ready < 0) {
      if (errno == EINTR) continue;
      eof = 1;
      break;
    }
    if (ready == 0) continue;
    if (!(pfd.revents & (POLLIN | POLLHUP | POLLERR))) continue;
    if (used >= sizeof buffer - 1) used = 0;
    n = read(read_fd, buffer + used, sizeof buffer - 1 - used);
    if (n < 0) {
      if (errno == EINTR) continue;
      eof = 1;
      break;
    }
    if (n == 0) {
      eof = 1;
      break;
    }
    used += (size_t)n;
    buffer[used] = 0;
    probe_take_lines(buffer, &used, &identity_seen, &init_seen, &answer, driver, driver_size, why,
                     why_size);
  }
  if (answer == ANSWER_OK) {
    int reached_eof = 0, killed = 0;

    while (!reached_eof) {
      int64_t now = mono_ms();
      struct pollfd pfd;
      int ready;
      ssize_t n;

      if (now >= deadline) {
        killed = 1;
        kill(pid, SIGKILL);
        break;
      }
      pfd.fd = read_fd;
      pfd.events = POLLIN;
      pfd.revents = 0;
      ready = poll(&pfd, 1, (int)(deadline - now));
      if (ready < 0) {
        if (errno == EINTR) continue;
        reached_eof = 1;
        break;
      }
      if (ready == 0) continue;
      if (!(pfd.revents & (POLLIN | POLLHUP | POLLERR))) continue;
      n = read(read_fd, buffer, sizeof buffer);
      if (n == 0) {
        reached_eof = 1;
        break;
      }
      if (n < 0) {
        if (errno == EINTR) continue;
        reached_eof = 1;
        break;
      }
    }
    close(read_fd);
    if (killed || !probe_deadline_wait_reap(pid, deadline)) {
      if (!killed) kill(pid, SIGKILL);
      reap_probe(pid, NULL);
    }
    return 1;
  }
  close(read_fd);
  if (answer == ANSWER_NOEXEC) {
    reap_probe(pid, NULL);
    return 1;
  }
  if (answer == ANSWER_NODRIVER || answer == ANSWER_FAIL) {
    reap_probe(pid, NULL);
    return 0;
  }
  if (timed_out) {
    kill(pid, SIGKILL);
    reap_probe(pid, NULL);
    if (init_seen)
      snprintf(why, why_size, "opening the audio device did not return in time (%d s)",
               AUDIO_PROBE_DEADLINE_MS / 1000);
    else
      snprintf(why, why_size, "starting the audio driver did not return in time (%d s)",
               AUDIO_PROBE_DEADLINE_MS / 1000);
    return 0;
  }
  if (!identity_seen && reap_probe(pid, &probe_status) && WIFEXITED(probe_status)) return 1;
  snprintf(why, why_size, "the audio probe ended without an answer");
  return 0;
}
#endif

void plat_audio_probe_entry(int argc, char **argv)
{
  audio_probe_entry_offered = 1;
#ifdef __linux__
  if (audio_probe_requested(argc, argv)) {
    long parent;

    parse_decimal_pid(argv[3], &parent);
    probe_process(parent);
  }
#else
  (void)argc;
  (void)argv;
#endif
}

static void open_audio(void)
{
  SDL_AudioSpec want, have;

  /* The audio open can stall for ever inside the sound library when no sound
     server answers, and a stall in another process can be killed. */
  if (audio_probe_entry_offered) {
#ifdef __linux__
    char driver[256], why[512];

    if (!audio_probe_before_open(driver, sizeof driver, why, sizeof why)) {
      report_sound_off_driver(driver, why);
      return;
    }
#endif
  }
  if (SDL_InitSubSystem(SDL_INIT_AUDIO) != 0) {
    report_sound_off(SDL_GetError());
    return;
  }
  fill_audio_want(&want);
  SDL_zero(have);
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
  /* The game's own SIGINT and SIGTERM handlers give the exit its reason;
     SDL's would turn both into an anonymous SDL_QUIT event. */
  SDL_SetHint(SDL_HINT_NO_SIGNAL_HANDLERS, "1");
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
  quit_reason = NULL;
  release_all_keys();
  keyboard_ignored = 0;
  steam_line_printed = 0;
  audio_filled_once = 0;
  memset(&notes, 0, sizeof notes);
  open_audio();
  choose_controller();
  controller_report[0] = 0;
  report_controllers("");
  return 1;
}

void plat_shutdown(void)
{
  if (controller) {
    SDL_GameControllerClose(controller);
    controller = NULL;
    controller_id = -1;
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
  uint64_t started;

  if (!renderer || !texture || !pixels) return;
  if (width <= 0 || height <= 0) return;
  if (width > LOGICAL_W) width = LOGICAL_W;
  if (height > LOGICAL_H) height = LOGICAL_H;
  started = SDL_GetPerformanceCounter();
  SDL_UpdateTexture(texture, NULL, pixels, LOGICAL_W * (int)sizeof(uint32_t));
  SDL_SetRenderDrawColor(renderer, 0, 0, 0, 255);
  SDL_RenderClear(renderer);
  src.x = 0;
  src.y = 0;
  src.w = width;
  src.h = height;
  SDL_RenderCopy(renderer, texture, &src, NULL);
  SDL_RenderPresent(renderer);
  notes.present_ms += elapsed_ms(started);
}

void plat_keep_keyboard(int keep)
{
  keyboard_too = keep;
}

static unsigned controller_buttons(void)
{
  unsigned buttons = 0;
  Sint16 x, y;

  if (!controller) return 0;
  for (unsigned i = 0; i < sizeof pad_bindings / sizeof pad_bindings[0]; i++)
    if (SDL_GameControllerGetButton(controller, pad_bindings[i].button)) buttons |= pad_bindings[i].pad;
  x = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTX);
  y = SDL_GameControllerGetAxis(controller, SDL_CONTROLLER_AXIS_LEFTY);
  if (x <= -STICK_THRESHOLD) buttons |= PAD_LEFT;
  if (x >= STICK_THRESHOLD) buttons |= PAD_RIGHT;
  if (y <= -STICK_THRESHOLD) buttons |= PAD_UP;
  if (y >= STICK_THRESHOLD) buttons |= PAD_DOWN;
  return buttons;
}

/* Steam's desktop layout types keys for the same presses the pad reports
   (A types Return, which is Start), so once the pad has been used the
   keyboard's game keys would only ever double or corrupt its input. Keys
   held at this moment need no release: plat_poll_pad masks them all. */
static void ignore_keyboard(void)
{
  keyboard_ignored = 1;
  fprintf(stderr, "ristar: controller in use, keyboard game keys ignored (--keyboard-too to keep both)\n");
}

static int beyond_dead_zone(SDL_GameControllerAxis axis)
{
  Sint16 value = SDL_GameControllerGetAxis(controller, axis);

  return value <= -STICK_THRESHOLD || value >= STICK_THRESHOLD;
}

/* Every button counts, mapped or not: in Steam's desktop layout Y opens
   Steam's keyboard (the owner's report of 2026-12-10). */
static int controller_used(void)
{
  if (!controller) return 0;
  for (int b = 0; b < SDL_CONTROLLER_BUTTON_MAX; b++)
    if (SDL_GameControllerGetButton(controller, (SDL_GameControllerButton)b)) return 1;
  return beyond_dead_zone(SDL_CONTROLLER_AXIS_LEFTX) || beyond_dead_zone(SDL_CONTROLLER_AXIS_LEFTY) ||
         beyond_dead_zone(SDL_CONTROLLER_AXIS_RIGHTX) || beyond_dead_zone(SDL_CONTROLLER_AXIS_RIGHTY);
}

unsigned plat_poll_pad(int player)
{
  pump_events();
  if (player != 0) return 0;
  if (!keyboard_too && !keyboard_ignored && controller_used()) ignore_keyboard();
  return keyboard_ignored ? controller_buttons() : key_buttons | controller_buttons();
}

int plat_quit_requested(void)
{
  return quit_reason != NULL;
}

const char *plat_quit_reason(void)
{
  return quit_reason;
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
  if (queued > AUDIO_MAX_QUEUED_FRAMES) {
    notes.audio_dropped++;
    notes.queued_before = notes.queued_after = queued;
    return;
  }
  /* An empty queue means the device ran dry (or has just opened): refill the
     cushion at once instead of crackling until the pacing catches up. */
  if (queued == 0 && (uint32_t)frame_count < AUDIO_TARGET_FRAMES)
    SDL_QueueAudio(audio_device, silence,
                   (AUDIO_TARGET_FRAMES - (uint32_t)frame_count) * AUDIO_BYTES_PER_FRAME);
  SDL_QueueAudio(audio_device, stereo_samples, (Uint32)frame_count * AUDIO_BYTES_PER_FRAME);
  notes.queued_before = queued;
  notes.queued_after = audio_queued_frames();
  if (queued == 0 && audio_filled_once) notes.audio_refills++;
  audio_filled_once = 1;
}

void plat_take_frame_notes(struct plat_frame_notes *out)
{
  *out = notes;
  memset(&notes, 0, sizeof notes);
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
