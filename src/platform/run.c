#include "run.h"

#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "movie.h"
#include "platform.h"
#include "snapshot.h"
#include "trace.h"
#include "vdp.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern struct trace m68k_trace_state;

static struct run_options opts;
static struct movie movie;
static struct snapshot_writer writer;
static int have_movie, have_writer;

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
          "  --scale N           window scale (default 3)\n");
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

int run_begin(const struct run_options *o)
{
  opts = *o;

  if (!bus_load_rom(o->rom)) {
    fprintf(stderr, "cannot read ROM image %s\n", o->rom);
    return 0;
  }
  if (o->movie) {
    if (!movie_load(&movie, o->movie)) {
      fprintf(stderr, "cannot read movie %s\n", o->movie);
      return 0;
    }
    have_movie = 1;
  }
  if (o->out) {
    if (!snapshot_writer_open(&writer, o->out, o->frame_every, o->state_every)) {
      fprintf(stderr, "cannot write run directory %s\n", o->out);
      return 0;
    }
    have_writer = 1;
  }

  trace_init(&m68k_trace_state);
  if (o->trace_hash) {
    m68k_trace_state.hash_file = fopen(o->trace_hash, "w");
    if (!m68k_trace_state.hash_file) {
      fprintf(stderr, "cannot write trace hash %s\n", o->trace_hash);
      return 0;
    }
  }
  if (o->trace_dump) {
    m68k_trace_state.dump_file = fopen(o->trace_dump, "w");
    if (!m68k_trace_state.dump_file) {
      fprintf(stderr, "cannot write trace dump %s\n", o->trace_dump);
      return 0;
    }
  }
  m68k_trace_state.dump_from = o->trace_from;
  m68k_trace_state.dump_count = o->trace_count;

  if (!plat_init("Ristar", o->scale)) {
    fprintf(stderr, "cannot initialise the platform backend\n");
    return 0;
  }
  hw_reset();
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

void run_frame_done(void)
{
  int width = vdp_display_width();

  if (have_writer) {
    struct snapshot s;
    fill_snapshot(&s);
    for (int y = 0; y < SNAP_FB_H; y++)
      for (int x = 0; x < SNAP_FB_W; x++)
        if (y >= 224 || x >= width) vdp.fb[y * SNAP_FB_W + x] = 0;
    snapshot_writer_frame(&writer, hw_frame, &s, vdp.fb, width, 224);
  }

  plat_present(vdp.fb, width, 224);
  plat_pace_frame();

  if (opts.frames && hw_frame + 1 >= opts.frames) {
    run_end();
    exit(0);
  }
  if (plat_quit_requested()) {
    run_end();
    exit(0);
  }
}

unsigned run_pad(int port)
{
  if (have_movie) return port == 0 ? movie_buttons(&movie, hw_frame) : 0;
  return plat_poll_pad(port);
}

void run_end(void)
{
  if (have_writer) {
    snapshot_writer_close(&writer);
    have_writer = 0;
  }
  trace_close(&m68k_trace_state);
  plat_shutdown();
}
