#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

#include "vdp.h"

struct vdp vdp;

#define STATE_SIZE (65536 + 65536 + 128 + 80 + 24 + 72)
#define MAX_W 320
#define MAX_H 240

struct ppm {
  int w, h;
  uint8_t *rgb;
};

static int cmp_state(const void *a, const void *b)
{
  unsigned x = *(const unsigned *)a, y = *(const unsigned *)b;
  return x < y ? -1 : x > y;
}

static unsigned *find_states(const char *dir, int *count)
{
  char path[4096];
  snprintf(path, sizeof path, "%s/state", dir);
  DIR *d = opendir(path);
  if (!d) {
    fprintf(stderr, "cannot open %s\n", path);
    exit(2);
  }
  unsigned *states = NULL;
  int n = 0, cap = 0;
  struct dirent *e;
  while ((e = readdir(d))) {
    unsigned v;
    char tail[8];
    if (sscanf(e->d_name, "%6u%7s", &v, tail) == 2 && !strcmp(tail, ".bin")) {
      if (n == cap) {
        cap = cap ? cap * 2 : 256;
        states = realloc(states, (size_t)cap * sizeof *states);
      }
      states[n++] = v;
    }
  }
  closedir(d);
  qsort(states, (size_t)n, sizeof *states, cmp_state);
  *count = n;
  return states;
}

static int load_state(const char *dir, unsigned frame)
{
  char path[4096];
  snprintf(path, sizeof path, "%s/state/%06u.bin", dir, frame);
  FILE *f = fopen(path, "rb");
  if (!f) return 0;
  uint8_t buf[STATE_SIZE];
  size_t got = fread(buf, 1, sizeof buf, f);
  fclose(f);
  if (got != sizeof buf) {
    fprintf(stderr, "state %u: short file (%zu bytes)\n", frame, got);
    return 0;
  }
  memcpy(vdp.vram, buf + 0x10000, 0x10000);
  const uint8_t *cram = buf + 0x10000 + 0x10000;
  const uint8_t *vsram = cram + 128;
  const uint8_t *regs = vsram + 80;
  for (int i = 0; i < 64; i++)
    vdp.cram[i] = (uint16_t)((cram[2 * i] << 8) | cram[2 * i + 1]);
  for (int i = 0; i < 40; i++)
    vdp.vsram[i] = (uint16_t)((vsram[2 * i] << 8) | vsram[2 * i + 1]);
  memcpy(vdp.reg, regs, 24);
  return 1;
}

static int load_ppm(const char *dir, unsigned frame, struct ppm *p)
{
  char path[4096];
  snprintf(path, sizeof path, "%s/frames/%06u.ppm", dir, frame);
  FILE *f = fopen(path, "rb");
  if (!f) return 0;
  char magic[3] = {0};
  int w, h, maxval;
  if (fscanf(f, "%2s %d %d %d", magic, &w, &h, &maxval) != 4 ||
      strcmp(magic, "P6") || maxval != 255 || w <= 0 || h <= 0 || w > MAX_W || h > MAX_H) {
    fclose(f);
    return 0;
  }
  fgetc(f);
  size_t bytes = (size_t)w * (size_t)h * 3;
  uint8_t *rgb = malloc(bytes);
  if (!rgb || fread(rgb, 1, bytes, f) != bytes) {
    free(rgb);
    fclose(f);
    return 0;
  }
  fclose(f);
  p->w = w;
  p->h = h;
  p->rgb = rgb;
  return 1;
}

static void render_all(void)
{
  for (int y = 0; y < 224; y++) vdp_render_line(y);
}

static long count_diff(const struct ppm *p)
{
  int w = vdp_display_width();
  int h = p->h < 224 ? p->h : 224;
  if (p->w != w) return (long)w * h;
  long diff = 0;
  for (int y = 0; y < h; y++) {
    for (int x = 0; x < w; x++) {
      uint32_t a = vdp.fb[y * VDP_FB_W + x] & 0xffffff;
      const uint8_t *e = p->rgb + ((size_t)y * (size_t)p->w + (size_t)x) * 3;
      uint32_t b = ((uint32_t)e[0] << 16) | ((uint32_t)e[1] << 8) | e[2];
      if (a != b) diff++;
    }
  }
  return diff;
}

static void write_ppm(const char *path, int width, int height)
{
  FILE *f = fopen(path, "wb");
  if (!f) {
    fprintf(stderr, "cannot write %s\n", path);
    exit(2);
  }
  fprintf(f, "P6\n%d %d\n255\n", width, height);
  for (int y = 0; y < height; y++) {
    for (int x = 0; x < width; x++) {
      uint32_t p = vdp.fb[y * VDP_FB_W + x];
      uint8_t rgb[3] = {(uint8_t)(p >> 16), (uint8_t)(p >> 8), (uint8_t)p};
      fwrite(rgb, 1, 3, f);
    }
  }
  fclose(f);
}

static int read_floor(const char *path, long *floor)
{
  errno = 0;
  FILE *f = fopen(path, "rb");
  if (!f) {
    printf("FAIL: check-vdp-render floor file %s %s\n", path,
           errno == ENOENT ? "missing" : "unreadable");
    return 0;
  }
  char buf[256];
  size_t got = fread(buf, 1, sizeof buf - 1, f);
  int bad = ferror(f);
  int extra = 0;
  if (!bad && got == sizeof buf - 1) {
    int c;
    while ((c = fgetc(f)) != EOF)
      if (c != ' ' && c != '\t' && c != '\r' && c != '\n') extra = 1;
    if (ferror(f)) bad = 1;
  }
  fclose(f);
  if (bad) {
    printf("FAIL: check-vdp-render floor file %s unreadable\n", path);
    return 0;
  }
  buf[got] = 0;
  char *end;
  errno = 0;
  long v = strtol(buf, &end, 10);
  if (extra || end == buf || errno == ERANGE || v < 0) {
    printf("FAIL: check-vdp-render floor file %s not a number\n", path);
    return 0;
  }
  while (*end == ' ' || *end == '\t' || *end == '\r' || *end == '\n') end++;
  if (*end) {
    printf("FAIL: check-vdp-render floor file %s not a number\n", path);
    return 0;
  }
  *floor = v;
  return 1;
}

int main(int argc, char **argv)
{
  if (argc < 2) {
    fprintf(stderr, "usage: %s DIR --floor FILE [--dump N OUT.ppm]\n", argv[0]);
    return 2;
  }
  const char *dir = argv[1];
  const char *floor_path = NULL;
  int dump = -1;
  const char *dump_path = NULL;
  for (int i = 2; i < argc; i++) {
    if (!strcmp(argv[i], "--floor") && i + 1 < argc) {
      floor_path = argv[++i];
    } else if (!strcmp(argv[i], "--dump") && i + 2 < argc) {
      dump = atoi(argv[i + 1]);
      dump_path = argv[i + 2];
      i += 2;
    } else {
      fprintf(stderr, "unknown argument %s\n", argv[i]);
      return 2;
    }
  }
  if (!floor_path) {
    fprintf(stderr, "usage: %s DIR --floor FILE [--dump N OUT.ppm]\n", argv[0]);
    return 2;
  }
  long floor;
  if (!read_floor(floor_path, &floor)) return 1;

  int nstates = 0;
  unsigned *states = find_states(dir, &nstates);

  if (dump >= 0) {
    int found = 0;
    for (int i = 0; i < nstates; i++)
      if ((int)states[i] == dump) found = 1;
    if (!found) {
      fprintf(stderr, "no state %d in %s\n", dump, dir);
      return 2;
    }
    load_state(dir, (unsigned)dump);
    render_all();
    write_ppm(dump_path, vdp_display_width(), 224);
  }

  int exact = 0, near = 0;
  long total_diff = 0;
  for (int i = 0; i < nstates; i++) {
    unsigned s = states[i];
    if (!load_state(dir, s)) continue;
    render_all();
    long best = -1;
    unsigned best_frame = s;
    struct ppm p;
    if (load_ppm(dir, s, &p)) {
      long d = count_diff(&p);
      best = d;
      best_frame = s;
      free(p.rgb);
    }
    if (load_ppm(dir, s + 1, &p)) {
      long d = count_diff(&p);
      if (best < 0 || d < best) {
        best = d;
        best_frame = s + 1;
      }
      free(p.rgb);
    }
    if (best < 0) {
      printf("state %u: no reference frame %u or %u\n", s, s, s + 1);
      continue;
    }
    total_diff += best;
    if (best == 0) {
      exact++;
    } else {
      if (best <= 64) near++;
      printf("state %u: diff=%ld (vs frame %u) width=%d regs: r0=%02x r1=%02x r11=%02x r12=%02x r16=%02x r17=%02x r18=%02x\n",
             s, best, best_frame, vdp_display_width(), vdp.reg[0], vdp.reg[1], vdp.reg[11],
             vdp.reg[12], vdp.reg[16], vdp.reg[17], vdp.reg[18]);
    }
  }
  printf("states=%d exact=%d near=%d total_diff_pixels=%ld\n", nstates, exact, near, total_diff);
  if ((long)exact >= floor) {
    if ((long)exact > floor)
      printf("check-vdp-render: floor can be raised to %d\n", exact);
    printf("PASS: check-vdp-render exact=%d/%d floor=%ld\n", exact, nstates, floor);
    return 0;
  }
  printf("FAIL: check-vdp-render exact=%d/%d below floor=%ld\n", exact, nstates, floor);
  return 1;
}
