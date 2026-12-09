#ifndef SNAPSHOT_H
#define SNAPSHOT_H

/* Per-frame machine state dump shared by the game's headless backend and the test oracle,
   so tools/compare_runs.py can diff the two byte for byte. All multi-byte values big-endian. */

#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

#define SNAP_FB_W 320
#define SNAP_FB_H 240

struct snapshot {
  uint8_t ram[0x10000];
  uint8_t vram[0x10000];
  uint8_t cram[128];
  uint8_t vsram[80];
  uint8_t vdp_regs[24];
  uint32_t cpu[18];
};

struct snapshot_writer {
  char dir[3072];
  unsigned frame_every, state_every;
  FILE *hashes;
};

static inline uint32_t snap_crc32(const void *data, size_t n)
{
  static uint32_t table[256];
  if (!table[1]) {
    for (uint32_t i = 0; i < 256; i++) {
      uint32_t c = i;
      for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1;
      table[i] = c;
    }
  }
  uint32_t c = 0xffffffffu;
  const uint8_t *p = data;
  while (n--) c = table[(c ^ *p++) & 0xff] ^ (c >> 8);
  return ~c;
}

static inline int snapshot_writer_open(struct snapshot_writer *w, const char *dir,
                                       unsigned frame_every, unsigned state_every)
{
  char path[4096];
  snprintf(w->dir, sizeof(w->dir), "%s", dir);
  w->frame_every = frame_every;
  w->state_every = state_every;
  mkdir(dir, 0777);
  snprintf(path, sizeof(path), "%s/frames", dir);
  mkdir(path, 0777);
  snprintf(path, sizeof(path), "%s/state", dir);
  mkdir(path, 0777);
  snprintf(path, sizeof(path), "%s/hashes.txt", dir);
  w->hashes = fopen(path, "w");
  if (!w->hashes) return 0;
  fprintf(w->hashes, "# frame fb ram vram cram vsram regs\n");
  return 1;
}

static inline void snapshot_writer_frame(struct snapshot_writer *w, unsigned frame,
                                         const struct snapshot *s, const uint32_t *fb,
                                         int fb_w, int fb_h)
{
  char path[4096];
  fprintf(w->hashes, "%u %08x %08x %08x %08x %08x %08x\n", frame,
          snap_crc32(fb, SNAP_FB_W * SNAP_FB_H * sizeof(uint32_t)),
          snap_crc32(s->ram, sizeof(s->ram)), snap_crc32(s->vram, sizeof(s->vram)),
          snap_crc32(s->cram, sizeof(s->cram)), snap_crc32(s->vsram, sizeof(s->vsram)),
          snap_crc32(s->vdp_regs, sizeof(s->vdp_regs)));
  if (w->frame_every && frame % w->frame_every == 0) {
    snprintf(path, sizeof(path), "%s/frames/%06u.ppm", w->dir, frame);
    FILE *f = fopen(path, "wb");
    if (f) {
      fprintf(f, "P6\n%d %d\n255\n", fb_w, fb_h);
      for (int y = 0; y < fb_h; y++)
        for (int x = 0; x < fb_w; x++) {
          uint32_t p = fb[y * SNAP_FB_W + x];
          uint8_t rgb[3] = { p >> 16, p >> 8, p };
          fwrite(rgb, 1, 3, f);
        }
      fclose(f);
    }
  }
  if (w->state_every && frame % w->state_every == 0) {
    snprintf(path, sizeof(path), "%s/state/%06u.bin", w->dir, frame);
    FILE *f = fopen(path, "wb");
    if (f) {
      fwrite(s->ram, 1, sizeof(s->ram), f);
      fwrite(s->vram, 1, sizeof(s->vram), f);
      fwrite(s->cram, 1, sizeof(s->cram), f);
      fwrite(s->vsram, 1, sizeof(s->vsram), f);
      fwrite(s->vdp_regs, 1, sizeof(s->vdp_regs), f);
      for (int i = 0; i < 18; i++) {
        uint8_t be[4] = { s->cpu[i] >> 24, s->cpu[i] >> 16, s->cpu[i] >> 8, s->cpu[i] };
        fwrite(be, 1, 4, f);
      }
      fclose(f);
    }
  }
}

static inline void snapshot_writer_close(struct snapshot_writer *w)
{
  if (w->hashes) fclose(w->hashes);
  w->hashes = NULL;
}

#endif
