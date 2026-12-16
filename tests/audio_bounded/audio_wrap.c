#include <SDL.h>

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum wrap_mode {
  MODE_PASS,
  MODE_NEVER_INIT,
  MODE_NEVER_OPEN,
  MODE_LATE_INIT,
  MODE_LATE_OPEN,
  MODE_DELAY_READ,
  MODE_EXEC_OTHER,
  MODE_EXEC_FAIL,
  MODE_EXEC_FALSE,
  MODE_PROBE_KILL,
  MODE_PROBE_EXIT0,
  MODE_PROBE_EXIT1
};

int __real_SDL_InitSubSystem(Uint32 flags);
int __real_execv(const char *path, char *const argv[]);
pid_t __real_fork(void);
SDL_AudioDeviceID __real_SDL_OpenAudioDevice(const char *name, int iscapture,
                                             const SDL_AudioSpec *desired,
                                             SDL_AudioSpec *obtained, int allowed_changes);
void __real_SDL_CloseAudioDevice(SDL_AudioDeviceID device);
void __real_SDL_PauseAudioDevice(SDL_AudioDeviceID device, int pause_on);
int __real_SDL_QueueAudio(SDL_AudioDeviceID device, const void *data, Uint32 length);
Uint32 __real_SDL_GetQueuedAudioSize(SDL_AudioDeviceID device);

static int mode_loaded;
static enum wrap_mode mode;
static unsigned delay_ms;

static uint64_t now_ms(void)
{
  struct timespec now;

  clock_gettime(CLOCK_REALTIME, &now);
  return (uint64_t)now.tv_sec * 1000u + (uint64_t)now.tv_nsec / 1000000u;
}

static void load_mode(void)
{
  const char *value = getenv("AUDIO_WRAP_MODE");
  const char *delay = getenv("AUDIO_WRAP_DELAY_MS");

  if (mode_loaded) return;
  mode_loaded = 1;
  if (value && !strcmp(value, "never_init")) mode = MODE_NEVER_INIT;
  else if (value && !strcmp(value, "never_open")) mode = MODE_NEVER_OPEN;
  else if (value && !strcmp(value, "late_init")) mode = MODE_LATE_INIT;
  else if (value && (!strcmp(value, "late_open") || !strcmp(value, "late"))) mode = MODE_LATE_OPEN;
  else if (value && !strcmp(value, "delay_read")) mode = MODE_DELAY_READ;
  else if (value && !strcmp(value, "exec_other")) mode = MODE_EXEC_OTHER;
  else if (value && !strcmp(value, "exec_fail")) mode = MODE_EXEC_FAIL;
  else if (value && !strcmp(value, "exec_false")) mode = MODE_EXEC_FALSE;
  else if (value && !strcmp(value, "probe_kill")) mode = MODE_PROBE_KILL;
  else if (value && !strcmp(value, "probe_exit0")) mode = MODE_PROBE_EXIT0;
  else if (value && !strcmp(value, "probe_exit1")) mode = MODE_PROBE_EXIT1;
  else mode = MODE_PASS;
  if (delay && *delay) delay_ms = (unsigned)strtoul(delay, NULL, 10);
}

static int is_probe_process(void)
{
  static const char needle[] = "--internal-audio-probe";
  size_t needle_length = sizeof needle - 1;
  char data[4096];
  int fd;
  ssize_t n;

  fd = open("/proc/self/cmdline", O_RDONLY | O_CLOEXEC);
  if (fd < 0) return 0;
  n = read(fd, data, sizeof data);
  close(fd);
  if (n <= 0) return 0;
  for (ssize_t i = 0; i + (ssize_t)needle_length <= n; i++) {
    if ((i == 0 || data[i - 1] == 0) && !memcmp(data + i, needle, needle_length) &&
        (i + (ssize_t)needle_length == n || data[i + needle_length] == 0))
      return 1;
  }
  return 0;
}

static void write_ready(const char *path)
{
  int fd;

  if (!path || !*path) return;
  fd = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
  if (fd < 0) return;
  (void)!write(fd, "ready\n", 6);
  close(fd);
}

static void wrap_log(const char *fmt, ...) __attribute__((format(printf, 1, 2)));

static void wrap_log(const char *fmt, ...)
{
  const char *path = getenv("AUDIO_WRAP_LOG");
  char line[1024];
  va_list args;
  int prefix, body, fd;
  size_t length, done;

  if (!path || !*path) return;
  prefix = snprintf(line, sizeof line, "audio-wrap: pid=%ld ", (long)getpid());
  if (prefix < 0 || (size_t)prefix >= sizeof line) return;
  va_start(args, fmt);
  body = vsnprintf(line + prefix, sizeof line - (size_t)prefix, fmt, args);
  va_end(args);
  if (body < 0 || (size_t)(prefix + body) + 1 >= sizeof line) return;
  length = (size_t)(prefix + body);
  line[length++] = '\n';
  fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0644);
  if (fd < 0) return;
  done = 0;
  while (done < length) {
    ssize_t n = write(fd, line + done, length - done);
    if (n < 0) {
      if (errno == EINTR) continue;
      break;
    }
    done += (size_t)n;
  }
  close(fd);
}

static void sleep_ms(unsigned ms)
{
  struct timespec remaining;

  remaining.tv_sec = ms / 1000;
  remaining.tv_nsec = (long)(ms % 1000) * 1000000L;
  while (nanosleep(&remaining, &remaining) != 0 && errno == EINTR) {
  }
}

static void block_forever(void)
{
  for (;;) pause();
}

int __wrap_SDL_InitSubSystem(Uint32 flags)
{
  int rc;

  load_mode();
  if (!(flags & SDL_INIT_AUDIO)) return __real_SDL_InitSubSystem(flags);
  wrap_log("call=SDL_InitSubSystem flags=0x%x at=%llu", (unsigned)flags,
           (unsigned long long)now_ms());
  if (mode == MODE_PROBE_KILL && is_probe_process()) {
    kill(getpid(), SIGKILL);
    return -1;
  }
  if (mode == MODE_PROBE_EXIT0 && is_probe_process()) exit(0);
  if (mode == MODE_PROBE_EXIT1 && is_probe_process()) exit(1);
  if (mode == MODE_NEVER_INIT) {
    block_forever();
    return -1;
  }
  if (mode == MODE_LATE_INIT) sleep_ms(delay_ms);
  rc = __real_SDL_InitSubSystem(flags);
  wrap_log("return=SDL_InitSubSystem rc=%d at=%llu", rc, (unsigned long long)now_ms());
  return rc;
}

SDL_AudioDeviceID __wrap_SDL_OpenAudioDevice(const char *name, int iscapture,
                                             const SDL_AudioSpec *desired,
                                             SDL_AudioSpec *obtained, int allowed_changes)
{
  SDL_AudioDeviceID device;

  load_mode();
  if (!desired)
    wrap_log("call=SDL_OpenAudioDevice freq=none format=none channels=none samples=none at=%llu",
             (unsigned long long)now_ms());
  else
    wrap_log("call=SDL_OpenAudioDevice freq=%d format=%u channels=%u samples=%u at=%llu",
             desired->freq, (unsigned)desired->format, (unsigned)desired->channels,
             (unsigned)desired->samples, (unsigned long long)now_ms());
  if (mode == MODE_NEVER_OPEN) {
    block_forever();
    return 0;
  }
  if (mode == MODE_LATE_OPEN) sleep_ms(delay_ms);
  device = __real_SDL_OpenAudioDevice(name, iscapture, desired, obtained, allowed_changes);
  wrap_log("return=SDL_OpenAudioDevice device=%u at=%llu", (unsigned)device,
           (unsigned long long)now_ms());
  return device;
}

void __wrap_SDL_CloseAudioDevice(SDL_AudioDeviceID device)
{
  load_mode();
  wrap_log("call=SDL_CloseAudioDevice device=%u at=%llu", (unsigned)device,
           (unsigned long long)now_ms());
  __real_SDL_CloseAudioDevice(device);
}

void __wrap_SDL_PauseAudioDevice(SDL_AudioDeviceID device, int pause_on)
{
  load_mode();
  wrap_log("call=SDL_PauseAudioDevice device=%u pause=%d at=%llu", (unsigned)device, pause_on,
           (unsigned long long)now_ms());
  __real_SDL_PauseAudioDevice(device, pause_on);
}

int __wrap_SDL_QueueAudio(SDL_AudioDeviceID device, const void *data, Uint32 length)
{
  load_mode();
  wrap_log("call=SDL_QueueAudio device=%u bytes=%u at=%llu", (unsigned)device, (unsigned)length,
           (unsigned long long)now_ms());
  return __real_SDL_QueueAudio(device, data, length);
}

Uint32 __wrap_SDL_GetQueuedAudioSize(SDL_AudioDeviceID device)
{
  load_mode();
  wrap_log("call=SDL_GetQueuedAudioSize device=%u at=%llu", (unsigned)device,
           (unsigned long long)now_ms());
  return __real_SDL_GetQueuedAudioSize(device);
}

int __wrap_execv(const char *path, char *const argv[])
{
  load_mode();
  if (mode == MODE_EXEC_OTHER) {
    char *other_args[3];

    wrap_log("event=exec_other");
    other_args[0] = argv[0];
    other_args[1] = "--w8-unknown-option";
    other_args[2] = NULL;
    return __real_execv(path, other_args);
  }
  if (mode == MODE_EXEC_FAIL) {
    wrap_log("event=exec_fail");
    errno = ENOENT;
    return -1;
  }
  if (mode == MODE_EXEC_FALSE) {
    const char *foreign = getenv("AUDIO_WRAP_FOREIGN");
    char *foreign_args[2];

    if (!foreign || !*foreign) {
      wrap_log("event=exec_false_missing");
      errno = ENOENT;
      return -1;
    }
    wrap_log("event=exec_false");
    foreign_args[0] = (char *)foreign;
    foreign_args[1] = NULL;
    return __real_execv(foreign, foreign_args);
  }
  return __real_execv(path, argv);
}

pid_t __wrap_fork(void)
{
  pid_t pid;

  load_mode();
  pid = __real_fork();
  if (pid > 0 && mode == MODE_DELAY_READ) {
    const char *gate = getenv("AUDIO_WRAP_GATE");
    const char *ready = getenv("AUDIO_WRAP_READY");

    write_ready(ready);
    if (gate && *gate) {
      while (access(gate, F_OK) != 0) sleep_ms(5);
    } else if (delay_ms) {
      sleep_ms(delay_ms);
    }
  }
  return pid;
}
