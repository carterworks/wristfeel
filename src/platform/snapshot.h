#ifndef SNAPSHOT_H
#define SNAPSHOT_H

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
};

struct snapshot_writer {
  char dir[3072];
  unsigned frame_every;
  FILE *hashes;
};

/* CRC-32, eight bytes at a time: hashing is a third of a replay's time otherwise. */
static inline uint32_t snap_crc32(const void *data, size_t n)
{
  static uint32_t table[8][256];
  if (!table[0][1]) {
    for (uint32_t i = 0; i < 256; i++) {
      uint32_t c = i;
      for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1;
      table[0][i] = c;
    }
    for (int k = 1; k < 8; k++)
      for (uint32_t i = 0; i < 256; i++)
        table[k][i] = table[0][table[k - 1][i] & 0xff] ^ (table[k - 1][i] >> 8);
  }
  uint32_t c = 0xffffffffu;
  const uint8_t *p = data;
  for (; n >= 8; n -= 8, p += 8) {
    c ^= p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
    c = table[7][c & 0xff] ^ table[6][c >> 8 & 0xff] ^ table[5][c >> 16 & 0xff] ^ table[4][c >> 24]
        ^ table[3][p[4]] ^ table[2][p[5]] ^ table[1][p[6]] ^ table[0][p[7]];
  }
  while (n--) c = table[0][(c ^ *p++) & 0xff] ^ (c >> 8);
  return ~c;
}

static inline int snapshot_writer_open(struct snapshot_writer *w, const char *dir,
                                       unsigned frame_every)
{
  char path[4096];
  snprintf(w->dir, sizeof(w->dir), "%s", dir);
  w->frame_every = frame_every;
  mkdir(dir, 0777);
  snprintf(path, sizeof(path), "%s/frames", dir);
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
}

static inline void snapshot_writer_close(struct snapshot_writer *w)
{
  if (w->hashes) fclose(w->hashes);
  w->hashes = NULL;
}

#endif
