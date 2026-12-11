#include "run.h"

#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "movie.h"
#include "platform.h"
#include "session.h"
#include "snapshot.h"
#include "sound.h"
#include "trace.h"
#include "vdp.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

extern struct trace m68k_trace_state;

static struct run_options opts;
static struct movie movie;
static struct snapshot_writer writer;
static int have_movie, have_writer;
static double frame_work_started_ms, frame_cpu_started_ms;

static void usage(void)
{
  fprintf(stderr,
          "usage: ristar [options]\n"
          "  --rom FILE          cartridge image (default rom/ristar.md)\n"
          "  --movie FILE        input movie\n"
          "  --out DIR           write per-frame hashes, frames and states\n"
          "  --frames N          stop after N frames (0 = unlimited)\n"
          "  --frame-every K     write every K-th frame as a PPM\n"
          "  --state-every K     write every K-th frame state\n"
          "  --trace-hash FILE   per-instruction trace hash\n"
          "  --trace-dump FILE   per-instruction trace dump\n"
          "  --trace-from N      first traced instruction\n"
          "  --trace-count N     number of traced instructions\n"
          "  --scale N           window scale (default 3)\n"
          "  --wav FILE          write the game's audio as a 48 kHz stereo WAV\n"
          "  --sound-log FILE    write every YM2612 and PSG write with its master-clock time\n"
          "%s%s%s",
          plat_session
              ? "  --session-dir DIR   record the session's inputs there (default: local/sessions/ in the repository)\n"
              : "",
          plat_interactive
              ? "  --keyboard-too      keep the keyboard's game keys after a controller is used\n"
              : "",
          plat_test_configurations
              ? "  --z80-held          test configuration: hold the Z80 so that no sound driver runs\n"
              : "");
}

static const char *value_of(int argc, char **argv, int *i)
{
  if (*i + 1 >= argc) return NULL;
  return argv[++*i];
}

int run_parse_args(int argc, char **argv, struct run_options *o)
{
  *o = (struct run_options){ .rom = "rom/ristar.md", .scale = 3 };

  for (int i = 1; i < argc; i++) {
    const char *a = argv[i];
    const char *v;
    if (!strcmp(a, "--rom")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->rom = v;
    } else if (!strcmp(a, "--movie")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->movie = v;
    } else if (!strcmp(a, "--out")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->out = v;
    } else if (!strcmp(a, "--frames")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->frames = (unsigned)strtoul(v, NULL, 0);
    } else if (!strcmp(a, "--frame-every")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->frame_every = (unsigned)strtoul(v, NULL, 0);
    } else if (!strcmp(a, "--state-every")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->state_every = (unsigned)strtoul(v, NULL, 0);
    } else if (!strcmp(a, "--trace-hash")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->trace_hash = v;
    } else if (!strcmp(a, "--trace-dump")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->trace_dump = v;
    } else if (!strcmp(a, "--trace-from")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->trace_from = strtoull(v, NULL, 0);
    } else if (!strcmp(a, "--trace-count")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->trace_count = strtoull(v, NULL, 0);
    } else if (!strcmp(a, "--scale")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->scale = atoi(v);
    } else if (!strcmp(a, "--wav")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->wav = v;
    } else if (!strcmp(a, "--sound-log")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->sound_log = v;
    } else if (!strcmp(a, "--session-dir")) {
      if (!(v = value_of(argc, argv, &i))) goto bad;
      o->session_dir = v;
    } else if (!strcmp(a, "--keyboard-too")) {
      if (!plat_interactive) {
        fprintf(stderr, "--keyboard-too is for the binary with a window (build/ristar)\n");
        return 0;
      }
      o->keyboard_too = 1;
    } else if (!strcmp(a, "--z80-held")) {
      if (!plat_test_configurations) {
        fprintf(stderr, "--z80-held is a test configuration, available only in the headless "
                        "and trace binaries\n");
        return 0;
      }
      o->z80_held = 1;
    } else {
      fprintf(stderr, "unknown option %s\n", a);
      goto bad;
    }
    continue;
  bad:
    usage();
    return 0;
  }
  return 1;
}

const struct session_hooks *plat_session;

static void note_exit(int status, const char *fmt, ...) __attribute__((format(printf, 2, 3)));

static void note_exit(int status, const char *fmt, ...)
{
  va_list args;

  if (!plat_session) return;
  va_start(args, fmt);
  plat_session->note_exit(status, fmt, args);
  va_end(args);
}

static int start_failed(const char *fmt, ...) __attribute__((format(printf, 1, 2)));

static int start_failed(const char *fmt, ...)
{
  char text[512];
  va_list args;

  va_start(args, fmt);
  vsnprintf(text, sizeof text, fmt, args);
  va_end(args);
  fprintf(stderr, "%s\n", text);
  note_exit(SESSION_EXIT_START_FAILED, "start-up failed: %s", text);
  return 0;
}

int run_begin(const struct run_options *o)
{
  opts = *o;

  if (!bus_load_rom(o->rom)) return start_failed("cannot read ROM image %s", o->rom);
  if (!sound_init(rom, rom_size)) return start_failed("cannot initialise sound");
  io_hold_z80(o->z80_held);
  if (o->wav && !sound_wav_open(o->wav)) return start_failed("cannot write WAV file %s", o->wav);
  if (o->sound_log && !sound_log_open(o->sound_log))
    return start_failed("cannot write sound log %s", o->sound_log);
  if (o->movie) {
    if (!movie_load(&movie, o->movie)) return start_failed("cannot read movie %s", o->movie);
    have_movie = 1;
  }
  if (o->out) {
    if (!snapshot_writer_open(&writer, o->out, o->frame_every, o->state_every))
      return start_failed("cannot write run directory %s", o->out);
    have_writer = 1;
  }

  trace_init(&m68k_trace_state);
  if (o->trace_hash) {
    m68k_trace_state.hash_file = fopen(o->trace_hash, "w");
    if (!m68k_trace_state.hash_file) return start_failed("cannot write trace hash %s", o->trace_hash);
  }
  if (o->trace_dump) {
    m68k_trace_state.dump_file = fopen(o->trace_dump, "w");
    if (!m68k_trace_state.dump_file) return start_failed("cannot write trace dump %s", o->trace_dump);
  }
  m68k_trace_state.dump_from = o->trace_from;
  m68k_trace_state.dump_count = o->trace_count;

  plat_keep_keyboard(o->keyboard_too);
  if (!plat_init("Ristar", o->scale)) return start_failed("cannot initialise the platform backend");
  if (plat_session && !have_movie) plat_session->open(o->session_dir);
  hw_reset();
  if (plat_session) plat_session->running();
  return 1;
}

static void fill_snapshot(struct snapshot *s)
{
  memset(s, 0, sizeof *s);
  memcpy(s->ram, ram, sizeof ram);
  memcpy(s->vram, vdp.vram, sizeof vdp.vram);
  for (int i = 0; i < 64; i++) {
    s->cram[2 * i] = (uint8_t)(vdp.cram[i] >> 8);
    s->cram[2 * i + 1] = (uint8_t)vdp.cram[i];
  }
  for (int i = 0; i < 40; i++) {
    s->vsram[2 * i] = (uint8_t)(vdp.vsram[i] >> 8);
    s->vsram[2 * i + 1] = (uint8_t)vdp.vsram[i];
  }
  memcpy(s->vdp_regs, vdp.reg, 24);
  for (int i = 0; i < 8; i++) {
    s->cpu[i] = g_cpu.d[i];
    s->cpu[8 + i] = g_cpu.a[i];
  }
  s->cpu[16] = g_cpu.pc;
  s->cpu[17] = m68k_get_sr(&g_cpu);
}

static double clock_ms(clockid_t clock)
{
  struct timespec now;

  clock_gettime(clock, &now);
  return (double)now.tv_sec * 1000.0 + (double)now.tv_nsec / 1e6;
}

/* The work of a frame runs from the end of one wait for the sound device to
   the start of the next; the first frame also loads the game, so it is not
   timed. The thread's CPU time beside it tells a busy frame from one in which
   the game was not running (another program had the CPU, or a call blocked). */
static void note_frame_timing(void)
{
  struct plat_frame_notes notes;

  plat_take_frame_notes(&notes);
  if (frame_work_started_ms == 0.0) return;
  plat_session->frame_timing(hw_frame, clock_ms(CLOCK_MONOTONIC) - frame_work_started_ms,
                             clock_ms(CLOCK_THREAD_CPUTIME_ID) - frame_cpu_started_ms, &notes);
}

void run_frame_done(void)
{
  int width = vdp_display_width();
  int16_t audio[2 * SOUND_MAX_FRAME_OUTPUT];
  size_t audio_frames = sound_frame_end((int64_t)(hw_frame + 1) * HW_FRAME_MCLK, audio,
                                        SOUND_MAX_FRAME_OUTPUT);

  plat_audio_submit(audio, (int)audio_frames);

  if (have_writer) {
    struct snapshot s;
    fill_snapshot(&s);
    for (int y = 0; y < SNAP_FB_H; y++)
      for (int x = 0; x < SNAP_FB_W; x++)
        if (y >= 224 || x >= width) vdp.fb[y * SNAP_FB_W + x] = 0;
    snapshot_writer_frame(&writer, hw_frame, &s, vdp.fb, width, 224);
  }

  plat_present(vdp.fb, width, 224);
  if (plat_session) note_frame_timing();
  plat_pace_frame();
  if (plat_session) {
    frame_work_started_ms = clock_ms(CLOCK_MONOTONIC);
    frame_cpu_started_ms = clock_ms(CLOCK_THREAD_CPUTIME_ID);
    plat_session->frames_done(hw_frame + 1);
  }

  if (opts.frames && hw_frame + 1 >= opts.frames) {
    run_end();
    note_exit(SESSION_EXIT_QUIT, "reached --frames %u", opts.frames);
    exit(SESSION_EXIT_QUIT);
  }
  if (plat_quit_requested()) {
    const char *reason = plat_quit_reason();
    run_end();
    note_exit(SESSION_EXIT_QUIT, "%s", reason ? reason : "quit requested");
    exit(SESSION_EXIT_QUIT);
  }
  int quit_signal = plat_session ? plat_session->quit_signal() : 0;
  if (quit_signal) {
    run_end();
    note_exit(SESSION_EXIT_SIGNAL_BASE + quit_signal, "signal %s at frame %u",
              plat_session->signal_name(quit_signal), hw_frame + 1);
    exit(SESSION_EXIT_SIGNAL_BASE + quit_signal);
  }
}

unsigned run_pad(int port)
{
  unsigned buttons;

  if (have_movie) return port == 0 ? movie_buttons(&movie, hw_frame) : 0;
  buttons = plat_poll_pad(port);
  if (port == 0 && plat_session) plat_session->record(hw_frame, buttons);
  return buttons;
}

void run_end(void)
{
  if (have_writer) {
    snapshot_writer_close(&writer);
    have_writer = 0;
  }
  trace_close(&m68k_trace_state);
  sound_shutdown();
  plat_shutdown();
}
