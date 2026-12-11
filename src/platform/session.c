#define _GNU_SOURCE
#include "session.h"

#include "audio.h"
#include "hw.h"
#include "movie.h"
#include "run.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

enum {
  SESSIONS_KEPT = 20,
  TEXT_MAX = 512,
};

static const int crash_signals[] = { SIGSEGV, SIGBUS, SIGFPE, SIGILL, SIGABRT };
static const int quit_signals[] = { SIGINT, SIGTERM };

static int guarded;
static int movie_fd = -1;
static char movie_path[PATH_MAX];
static char report_path[PATH_MAX];
static const char *kept_suffix = ".movie";
static unsigned last_buttons = ~0u;

static char exit_reason[TEXT_MAX];
static int exit_status;
static int exit_noted;

static char trap_text[TEXT_MAX];
static char stderr_line[TEXT_MAX];
static size_t stderr_line_length;

static int audio_fd = -1;
static char audio_path[PATH_MAX];
static volatile sig_atomic_t audio_refills;

struct frame_totals {
  unsigned frames, slow_frames, dropped_submits, writes, longest_frame;
  double work_ms, longest_frame_ms, longest_write_ms;
};

static struct frame_totals totals;
static double frame_write_ms;

static volatile sig_atomic_t frames_done;
static volatile sig_atomic_t running;
static volatile sig_atomic_t pending_quit_signal;

static void write_text(int fd, const char *text)
{
  size_t left = strlen(text);

  while (left) {
    ssize_t n = write(fd, text, left);
    if (n < 0) {
      if (errno == EINTR) continue;
      return;
    }
    text += n;
    left -= (size_t)n;
  }
}

static const char *unsigned_text(unsigned value, char buffer[16])
{
  char *p = buffer + 15;

  *p = 0;
  do {
    *--p = (char)('0' + value % 10);
    value /= 10;
  } while (value);
  return p;
}

const char *session_signal_name(int sig)
{
  switch (sig) {
    case SIGSEGV: return "SIGSEGV";
    case SIGBUS: return "SIGBUS";
    case SIGFPE: return "SIGFPE";
    case SIGILL: return "SIGILL";
    case SIGABRT: return "SIGABRT";
    case SIGINT: return "SIGINT";
    case SIGTERM: return "SIGTERM";
    default: return "an unexpected signal";
  }
}

/* Async-signal-safe: the crash and quit handlers end the process through it. */
static void write_signal_exit(int sig)
{
  char number[16];

  write_text(STDERR_FILENO, "ristar: exit: signal ");
  write_text(STDERR_FILENO, session_signal_name(sig));
  if (running) {
    write_text(STDERR_FILENO, " at frame ");
    write_text(STDERR_FILENO, unsigned_text((unsigned)frames_done, number));
  } else {
    write_text(STDERR_FILENO, " during start-up");
  }
  if (movie_fd >= 0) {
    write_text(STDERR_FILENO, "; inputs recorded in ");
    write_text(STDERR_FILENO, movie_path);
    write_text(movie_fd, "# exit: signal ");
    write_text(movie_fd, session_signal_name(sig));
    write_text(movie_fd, "\n# frames: ");
    write_text(movie_fd, unsigned_text((unsigned)frames_done, number));
    write_text(movie_fd, "\n");
  }
  if (audio_fd >= 0) {
    if (audio_refills) {
      write_text(STDERR_FILENO, "; ");
      write_text(STDERR_FILENO, unsigned_text((unsigned)audio_refills, number));
      write_text(STDERR_FILENO, audio_refills == 1 ? " audio refill, see " : " audio refills, see ");
      write_text(STDERR_FILENO, audio_path);
    }
    write_text(audio_fd, "# totals: ");
    write_text(audio_fd, unsigned_text((unsigned)audio_refills, number));
    write_text(audio_fd, " audio refill(s); exit by signal ");
    write_text(audio_fd, session_signal_name(sig));
    write_text(audio_fd, "\n");
  }
  write_text(STDERR_FILENO, "\n");
}

static void crash_handler(int sig, siginfo_t *info, void *context)
{
  int saved_errno = errno;

  (void)context;
  write_signal_exit(sig);
  /* SA_RESETHAND has restored the default action. A fault re-executes the
     faulting instruction on return, so the core shows where it happened; a
     signal sent with kill() or abort() has to be raised again. */
  if (info->si_code <= 0 || sig == SIGABRT) raise(sig);
  errno = saved_errno;
}

static void quit_handler(int sig)
{
  if (running && !pending_quit_signal) {
    pending_quit_signal = sig;
    return;
  }
  write_signal_exit(sig);
  _exit(SESSION_EXIT_SIGNAL_BASE + sig);
}

/* musl, which the web build uses, declares stderr const; only the native
   SDL binary calls session_guard(), and it links glibc. */
#ifdef __GLIBC__
static void remember_trap_text(const char *text, size_t size)
{
  for (size_t i = 0; i < size; i++) {
    if (text[i] != '\n') {
      if (stderr_line_length + 1 < sizeof stderr_line) stderr_line[stderr_line_length++] = text[i];
      continue;
    }
    stderr_line[stderr_line_length] = 0;
    if (!strncmp(stderr_line, "TRAP ", 5) || !strncmp(stderr_line, "UNKNOWN TARGET ", 15))
      snprintf(trap_text, sizeof trap_text, "%s%s", stderr_line[0] == 'T' ? "" : "TRAP ", stderr_line);
    stderr_line_length = 0;
  }
}

/* The traps print their reason and call exit(3) from the 68000 and Z80
   runtimes, which know nothing of sessions; a copy of everything written to
   stderr keeps that reason for the exit line. */
static ssize_t stderr_copy_write(void *cookie, const char *text, size_t size)
{
  (void)cookie;
  for (size_t done = 0; done < size;) {
    ssize_t n = write(STDERR_FILENO, text + done, size - done);
    if (n < 0) {
      if (errno == EINTR) continue;
      return done ? (ssize_t)done : -1;
    }
    done += (size_t)n;
  }
  remember_trap_text(text, size);
  return (ssize_t)size;
}

static void copy_stderr(void)
{
  cookie_io_functions_t copy = { .write = stderr_copy_write };
  FILE *copied = fopencookie(NULL, "w", copy);

  if (!copied) return;
  setvbuf(copied, NULL, _IONBF, 0);
  stderr = copied;
}
#else
static void copy_stderr(void)
{
}
#endif

/* A destructor rather than atexit(): glibc's atexit is a static stub from
   libc_nonshared.a that check-game-objects rejects, and glibc runs the
   program's destructors after every atexit handler, so this line stays last. */
static void write_audio_totals(const char *reason)
{
  char text[TEXT_MAX + 512];

  if (audio_fd < 0) return;
  snprintf(text, sizeof text,
           "# totals: %u frames timed, %u audio refill(s), %u frame(s) over budget (longest %.2f ms at "
           "frame %u), mean frame work %.2f ms, %u audio submit(s) dropped on a full queue, %u session "
           "write(s) (longest %.3f ms)\n# exit: %s\n",
           totals.frames, (unsigned)audio_refills, totals.slow_frames, totals.longest_frame_ms,
           totals.longest_frame, totals.frames ? totals.work_ms / totals.frames : 0.0, totals.dropped_submits,
           totals.writes, totals.longest_write_ms, reason);
  write_text(audio_fd, text);
  close(audio_fd);
  audio_fd = -1;
}

__attribute__((destructor)) static void print_exit_line(void)
{
  char line[TEXT_MAX + 3 * PATH_MAX + 96];
  char refills[PATH_MAX + 64] = "";
  char trailer[TEXT_MAX + 64];
  const char *reason = exit_reason;
  int abnormal = exit_status != SESSION_EXIT_QUIT;

  if (!guarded) return;
  if (!exit_noted) {
    abnormal = 1;
    reason = trap_text[0] ? trap_text : "exit() with no recorded reason";
  }
  if (audio_fd >= 0 && audio_refills)
    snprintf(refills, sizeof refills, "; %u audio refill%s, see %s", (unsigned)audio_refills,
             audio_refills == 1 ? "" : "s", audio_path);
  snprintf(line, sizeof line, "ristar: exit: %s%s%s%s%s%s\n", reason,
           abnormal && movie_fd >= 0 ? "; inputs recorded in " : "",
           abnormal && movie_fd >= 0 ? movie_path : "",
           report_path[0] ? "; report in " : "", report_path, refills);
  write_audio_totals(reason);
  if (movie_fd >= 0) {
    snprintf(trailer, sizeof trailer, "# exit: %s\n# frames: %u\n", reason, (unsigned)frames_done);
    write_text(movie_fd, trailer);
    close(movie_fd);
    movie_fd = -1;
  }
  write_text(STDERR_FILENO, line);
}

void session_guard(void)
{
  struct sigaction crash, quit;

  if (guarded) return;
  guarded = 1;
  memset(&crash, 0, sizeof crash);
  crash.sa_sigaction = crash_handler;
  crash.sa_flags = SA_SIGINFO | SA_RESETHAND;
  sigemptyset(&crash.sa_mask);
  for (unsigned i = 0; i < sizeof crash_signals / sizeof crash_signals[0]; i++)
    sigaction(crash_signals[i], &crash, NULL);
  memset(&quit, 0, sizeof quit);
  quit.sa_handler = quit_handler;
  sigemptyset(&quit.sa_mask);
  for (unsigned i = 0; i < sizeof quit_signals / sizeof quit_signals[0]; i++)
    sigaction(quit_signals[i], &quit, NULL);
  copy_stderr();
}

int session_binary_directory(char *dir, size_t size, const char *leaf)
{
  char exe[PATH_MAX];
  ssize_t n = readlink("/proc/self/exe", exe, sizeof exe - 1);
  char *slash;

  if (n > 0) {
    exe[n] = 0;
    slash = strrchr(exe, '/');
    if (slash) {
      *slash = 0;
      return snprintf(dir, size, "%s/%s", exe, leaf) < (int)size;
    }
  }
  return snprintf(dir, size, "build/%s", leaf) < (int)size;
}

/* The repository root is the binary's directory's parent (build/ristar);
   local/ there is never touched by a make target, unlike build/. */
static int default_session_directory(char *dir, size_t size)
{
  char binary_dir[PATH_MAX];
  char *slash;

  if (session_binary_directory(binary_dir, sizeof binary_dir, "")) {
    binary_dir[strlen(binary_dir) - 1] = 0;
    slash = strrchr(binary_dir, '/');
    if (slash && slash != binary_dir) {
      *slash = 0;
      return snprintf(dir, size, "%s/local/sessions", binary_dir) < (int)size;
    }
  }
  return snprintf(dir, size, "local/sessions") < (int)size;
}

static int make_directories(const char *dir)
{
  char path[PATH_MAX];

  if (snprintf(path, sizeof path, "%s", dir) >= (int)sizeof path) {
    errno = ENAMETOOLONG;
    return 0;
  }
  for (char *p = path + 1; *p; p++) {
    if (*p != '/') continue;
    *p = 0;
    if (mkdir(path, 0755) != 0 && errno != EEXIST) return 0;
    *p = '/';
  }
  return mkdir(path, 0755) == 0 || errno == EEXIST;
}

static int is_session_name(const struct dirent *entry)
{
  const char *name = entry->d_name;
  size_t length = strlen(name);
  size_t suffix = strlen(kept_suffix);

  if (length < 17 + suffix || strcmp(name + length - suffix, kept_suffix)) return 0;
  for (size_t i = 0; i < length - suffix; i++) {
    int digit = name[i] >= '0' && name[i] <= '9';
    if (i == 8 || i == 15) {
      if (name[i] != '-') return 0;
    } else if (!digit) {
      return 0;
    }
  }
  return 1;
}

void session_keep_newest(const char *dir, const char *suffix)
{
  struct dirent **entries;
  int keep = SESSIONS_KEPT - 1;
  int count;
  char path[PATH_MAX];

  kept_suffix = suffix;
  count = scandir(dir, &entries, is_session_name, alphasort);

  if (count < 0) return;
  for (int i = 0; i < count; i++) {
    if (i < count - keep) {
      snprintf(path, sizeof path, "%s/%s", dir, entries[i]->d_name);
      unlink(path);
    }
    free(entries[i]);
  }
  free(entries);
}

static double now_ms(void)
{
  struct timespec now;

  clock_gettime(CLOCK_MONOTONIC, &now);
  return (double)now.tv_sec * 1000.0 + (double)now.tv_nsec / 1e6;
}

static double frame_budget_ms(void)
{
  return (double)HW_FRAME_MCLK * 1000.0 / AUDIO_MASTER_CLOCK;
}

/* A failure here costs only the diagnosis, never the session, so it is one
   line and the game goes on. */
static void open_audio_log(const char *dir, const char *started)
{
  char header[1024];
  size_t length = strlen(movie_path) - strlen(".movie");

  snprintf(audio_path, sizeof audio_path, "%.*s.audio", (int)length, movie_path);
  session_keep_newest(dir, ".audio");
  audio_fd = open(audio_path, O_WRONLY | O_CREAT | O_EXCL | O_APPEND | O_CLOEXEC, 0644);
  if (audio_fd < 0) {
    fprintf(stderr, "ristar: session: no audio log: cannot create %s: %s\n", audio_path, strerror(errno));
    return;
  }
  snprintf(header, sizeof header,
           "# ristar audio log, session started %s, pid %ld (docs/notes/play.md, \"Audio\").\n"
           "# One line per audio refill (the sound device ran dry: an audible gap) and per frame\n"
           "# whose work took longer than the %.2f ms frame budget; totals at the end. Times in ms,\n"
           "# audio queue levels in 48 kHz sample frames (the game aims at %u).\n",
           started, (long)getpid(), frame_budget_ms(), 3u * 1024u);
  write_text(audio_fd, header);
}

int session_open(const char *dir)
{
  char default_dir[PATH_MAX];
  char stamp[32], header[512];
  time_t now = time(NULL);
  struct tm local;

  if (!dir) {
    default_session_directory(default_dir, sizeof default_dir);
    dir = default_dir;
  }
  if (!make_directories(dir)) {
    fprintf(stderr, "ristar: session: not recorded: cannot create %s: %s\n", dir, strerror(errno));
    return 0;
  }
  session_keep_newest(dir, ".movie");
  localtime_r(&now, &local);
  strftime(stamp, sizeof stamp, "%Y%m%d-%H%M%S", &local);
  snprintf(movie_path, sizeof movie_path, "%s/%s-%ld.movie", dir, stamp, (long)getpid());
  movie_fd = open(movie_path, O_WRONLY | O_CREAT | O_EXCL | O_APPEND | O_CLOEXEC, 0644);
  if (movie_fd < 0) {
    fprintf(stderr, "ristar: session: not recorded: cannot create %s: %s\n", movie_path, strerror(errno));
    return 0;
  }
  strftime(stamp, sizeof stamp, "%Y-%m-%d %H:%M:%S", &local);
  snprintf(header, sizeof header,
           "# ristar session started %s, pid %ld: player 1's pad as the game sampled it,\n"
           "# one line per change. Replay: build/ristar-headless --rom rom/ristar.md --movie THIS_FILE\n"
           "# --frames N with N from the frames: line at the end (absent after a kill: the last\n"
           "# line holds until then).\n",
           stamp, (long)getpid());
  write_text(movie_fd, header);
  fprintf(stderr, "ristar: session: recording inputs to %s\n", movie_path);
  open_audio_log(dir, stamp);
  return 1;
}

const char *session_movie_path(void)
{
  return movie_fd >= 0 ? movie_path : NULL;
}

int session_note_report(const char *path)
{
  snprintf(report_path, sizeof report_path, "%s", path);
  return guarded;
}

void session_record(unsigned frame, unsigned buttons)
{
  static const struct { unsigned bit; char letter; } letters[] = {
    { PAD_UP, 'U' }, { PAD_DOWN, 'D' }, { PAD_LEFT, 'L' }, { PAD_RIGHT, 'R' },
    { PAD_A, 'A' },  { PAD_B, 'B' },    { PAD_C, 'C' },    { PAD_START, 'S' },
  };
  char line[32];
  int length;
  double started, took;

  if (movie_fd < 0 || buttons == last_buttons) return;
  last_buttons = buttons;
  length = snprintf(line, sizeof line, "%u ", frame);
  for (unsigned i = 0; i < sizeof letters / sizeof letters[0]; i++)
    if (buttons & letters[i].bit) line[length++] = letters[i].letter;
  if (!buttons) line[length++] = '.';
  line[length++] = '\n';
  line[length] = 0;
  started = now_ms();
  write_text(movie_fd, line);
  took = now_ms() - started;
  frame_write_ms += took;
  totals.writes++;
  if (took > totals.longest_write_ms) totals.longest_write_ms = took;
}

struct frame_parts {
  double game, not_running, write, picture, events;
};

/* Wall time outside the measured calls, minus what the thread did not run
   for, is the game's own work; off-CPU time inside a measured call is that
   call blocking and stays with it. */
static struct frame_parts frame_parts(double work_ms, double cpu_ms, const struct plat_frame_notes *notes)
{
  struct frame_parts parts = { .write = frame_write_ms, .picture = notes->present_ms, .events = notes->events_ms };
  double outside_calls = work_ms - parts.write - parts.picture - parts.events;
  double off_cpu = work_ms - cpu_ms - parts.write - parts.picture - parts.events;

  parts.not_running = off_cpu > 0 ? off_cpu : 0;
  if (parts.not_running > outside_calls) parts.not_running = outside_calls > 0 ? outside_calls : 0;
  parts.game = outside_calls - parts.not_running;
  return parts;
}

static const char *slowest_part(const struct frame_parts *parts)
{
  const char *name = "game work";
  double longest = parts->game;

  if (parts->not_running > longest) {
    name = "not running (another program had the CPU)";
    longest = parts->not_running;
  }
  if (parts->write > longest) {
    name = "session write";
    longest = parts->write;
  }
  if (parts->picture > longest) {
    name = "picture rebuild";
    longest = parts->picture;
  }
  if (parts->events > longest) name = "window event burst";
  return name;
}

void session_frame_timing(unsigned frame, double work_ms, double cpu_ms, const struct plat_frame_notes *notes)
{
  char text[512];
  double budget = frame_budget_ms();

  if (audio_fd >= 0) {
    if (notes->audio_refills) {
      audio_refills += (sig_atomic_t)notes->audio_refills;
      snprintf(text, sizeof text, "frame %u audio refill: the device ran dry; queue %u -> %u\n", frame,
               notes->queued_before, notes->queued_after);
      write_text(audio_fd, text);
    }
    if (work_ms > budget) {
      struct frame_parts parts = frame_parts(work_ms, cpu_ms, notes);

      totals.slow_frames++;
      snprintf(text, sizeof text,
               "frame %u over budget: %.2f ms, mostly %s (game %.2f, not running %.2f, session write %.3f, "
               "picture %.2f, events %.2f in %u); audio queue %u -> %u\n",
               frame, work_ms, slowest_part(&parts), parts.game, parts.not_running, parts.write, parts.picture,
               parts.events, notes->events, notes->queued_before, notes->queued_after);
      write_text(audio_fd, text);
    }
  }
  totals.frames++;
  totals.work_ms += work_ms;
  totals.dropped_submits += notes->audio_dropped;
  if (work_ms > totals.longest_frame_ms) {
    totals.longest_frame_ms = work_ms;
    totals.longest_frame = frame;
  }
  frame_write_ms = 0;
}

void session_running(void)
{
  running = 1;
}

void session_frames_done(unsigned frames)
{
  frames_done = (sig_atomic_t)frames;
}

int session_quit_signal(void)
{
  return pending_quit_signal;
}

static void note(int status, const char *fmt, va_list args)
{
  vsnprintf(exit_reason, sizeof exit_reason, fmt, args);
  exit_status = status;
  exit_noted = 1;
}

void session_note_exit(int status, const char *fmt, ...)
{
  va_list args;

  va_start(args, fmt);
  note(status, fmt, args);
  va_end(args);
}

void session_exit(int status, const char *fmt, ...)
{
  va_list args;

  va_start(args, fmt);
  note(status, fmt, args);
  va_end(args);
  exit(status);
}

const struct session_hooks session_hooks = {
  .open = session_open,
  .record = session_record,
  .running = session_running,
  .frames_done = session_frames_done,
  .quit_signal = session_quit_signal,
  .signal_name = session_signal_name,
  .note_exit = note,
  .frame_timing = session_frame_timing,
};
