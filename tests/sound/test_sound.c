#include "sound.h"
#include "z80.h"

#include <dirent.h>
#include <inttypes.h>
#include <math.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>

#define FRAME SOUND_FRAME_MCLK
#define DRIVER_ROM 0x0CC599
#define DRIVER_SIZE 5723
#define SEGA_STUB_ROM 0x0002CA
#define SEGA_STUB_SIZE 38
#define PCM_TABLE_ROM 0x0CC100
#define PCM_TABLE_COUNT 59
/* 429 T of loop (docs/notes/assets_pcm.md 3.1) plus 3 T for each of the two
   banked-window reads per iteration; 6525 is the reference capture's dominant
   DAC interval (240916 of 273871 in level1). */
#define DAC_PERIOD (435 * 15)
#define DAC_LOOP_T 429
#define MAX_CAPTURES 64
#define RECORD_CAPACITY 262144
#define DELTA_RANGE 4096
#define LAG 64
#define AUDIO_RING 512
#define MAX_SECONDS 4096
/* Every reference capture starts with the same 3,700-sample click (the
   output filter settling at power-on), silent after it; sound.c does not model
   it.  A capture whose reference is silent after this many frames is compared
   as silence. */
#define REF_POWER_ON_FRAMES 4800

static uint8_t *g_rom;
static uint32_t g_rom_size;
static int g_failed;
static int16_t g_out[2 * SOUND_MAX_FRAME_OUTPUT];
static unsigned g_frame;

#define CHECK(cond, ...) do { \
  if (!(cond)) { printf("FAIL "); printf(__VA_ARGS__); printf("\n"); g_failed++; } \
} while (0)

struct write_rec {
  int64_t time;
  uint8_t is_psg, port, value, who;
};

/* The unit tests record into a fixed buffer; the replays never record, they
   compare each write as it happens (memory stays bounded whatever the
   capture length). */
static struct write_rec g_writes[RECORD_CAPACITY];
static size_t g_write_count;
static int g_record_overflow;

static void record_write(int64_t time, int is_psg, unsigned port, uint8_t value,
                         enum sound_source who)
{
  if (g_write_count == RECORD_CAPACITY) {
    g_record_overflow = 1;
    return;
  }
  g_writes[g_write_count++] = (struct write_rec){ time, (uint8_t)is_psg, (uint8_t)port,
                                                  value, (uint8_t)who };
}

static uint32_t be32(uint32_t addr)
{
  return ((uint32_t)g_rom[addr] << 24) | ((uint32_t)g_rom[addr + 1] << 16) |
         ((uint32_t)g_rom[addr + 2] << 8) | g_rom[addr + 3];
}

static int load_rom(const char *path)
{
  FILE *f = fopen(path, "rb");
  if (!f) return 0;
  g_rom = malloc(0x400000);
  if (!g_rom) {
    fclose(f);
    return 0;
  }
  g_rom_size = (uint32_t)fread(g_rom, 1, 0x400000, f);
  fclose(f);
  return g_rom_size > DRIVER_ROM + DRIVER_SIZE;
}

typedef void (*frame_sink)(const int16_t *stereo, size_t frames);

static frame_sink g_sink;

static size_t run_frames(unsigned count)
{
  size_t total = 0;
  for (unsigned i = 0; i < count; i++) {
    size_t n;
    g_frame++;
    n = sound_frame_end((int64_t)g_frame * FRAME, g_out, SOUND_MAX_FRAME_OUTPUT);
    if (g_sink) g_sink(g_out, n);
    total += n;
  }
  return total;
}

static void run_to_frame(unsigned frame)
{
  if (frame > g_frame) run_frames(frame - g_frame);
}

/* The boot traffic of docs/notes/z80_driver.md 1 at the times the reference
   capture shows it (build/ref-sound/<movie>/z80_bus.log, frames 0-171). */
static void boot_like_the_game(void)
{
  int64_t t;

  g_frame = 0;
  sound_bus_request(1, 791154);
  sound_reset_line(1, 791210);
  t = 791300;
  for (unsigned i = 0; i < SEGA_STUB_SIZE; i++)
    sound_m68k_write((uint16_t)i, g_rom[SEGA_STUB_ROM + i], t += 56);
  sound_reset_line(0, 797650);
  sound_bus_request(0, 797706);
  sound_reset_line(1, 797762);
  run_to_frame(3);
  sound_reset_line(0, 3368680);
  run_to_frame(164);
  sound_bus_request(1, 146996223);
  sound_reset_line(1, 147001053);
  t = 147002000;
  for (unsigned i = 0; i < 0x2000; i++) {
    sound_m68k_write((uint16_t)i, 0, t);
    t += 350;
    if (t >= (int64_t)(g_frame + 1) * FRAME) run_frames(1);
  }
  run_to_frame(167);
  sound_reset_line(1, 150262353);
  sound_bus_request(1, 150262605);
  t = 150263000;
  for (unsigned i = 0; i < DRIVER_SIZE; i++) {
    sound_m68k_write((uint16_t)i, g_rom[DRIVER_ROM + i], t);
    t += 154;
    if (t >= (int64_t)(g_frame + 1) * FRAME) run_frames(1);
  }
  run_to_frame(168);
  sound_reset_line(0, 151198218);
  sound_reset_line(1, 151198764);
  sound_bus_request(0, 151198904);
}

static void mailbox_init(int64_t t)
{
  static const uint16_t addr[9] = { 0x1FFE, 0x1FF5, 0x1FF4, 0x1FFA, 0x1FF9,
                                    0x1FEB, 0x1FEA, 0x1FF0, 0x1FEF };
  static const uint8_t value[9] = { 0x80, 0x80, 0, 0, 0, 0x80, 0, 0, 0 };

  sound_bus_request(1, t);
  for (unsigned i = 0; i < 9; i++) sound_m68k_write(addr[i], value[i], t + 200 + 120 * i);
  sound_bus_request(0, t + 1400);
}

/* The 68000 sender (0xC8992, docs/notes/assets_pcm.md 2.2) waits until the
   driver's 0x1FFF flag is clear with the bus held, then writes the kick and the
   record in the order 1,0,2,4,3,6,5,9,8,7. */
static int64_t send_record(int64_t t, uint16_t slot, const uint8_t record[10])
{
  static const uint8_t order[10] = { 1, 0, 2, 4, 3, 6, 5, 9, 8, 7 };

  for (;;) {
    sound_bus_request(1, t);
    if (sound_m68k_read(0x1FFF, t + 100) == 0) break;
    sound_bus_request(0, t + 200);
    t += 2000;
  }
  sound_m68k_write(0x1FFE, 0x80, t + 300);
  for (unsigned i = 0; i < 10; i++)
    sound_m68k_write((uint16_t)(slot + order[i]), record[order[i]], t + 420 + 119 * i);
  sound_bus_request(0, t + 1800);
  return t + 1800;
}

static void test_boot_and_idle(void)
{
  struct sound_stats st;
  uint64_t before;

  boot_like_the_game();
  sound_get_stats(&st);
  CHECK(st.parks == 1 && st.image_loads == 1,
        "boot: parks=%u image_loads=%u, want 1 and 1", st.parks, st.image_loads);
  run_to_frame(171);
  g_write_count = 0;
  mailbox_init(153393812);
  run_to_frame(172);
  sound_get_stats(&st);
  before = st.z80_tstates;
  run_to_frame(172 + 300);
  sound_get_stats(&st);
  {
    unsigned init_writes = 0;
    for (size_t i = 0; i < g_write_count; i++)
      if (g_writes[i].who == SOUND_Z80 && !g_writes[i].is_psg) init_writes++;
    CHECK(g_write_count >= 4 && g_writes[0].port == 0 && g_writes[0].value == 0x2B &&
          g_writes[1].port == 1 && g_writes[1].value == 0x80 &&
          g_writes[3].port == 1 && g_writes[3].value == 0x00,
          "driver init: first Z80 writes are not 2B=80, 2B=00 (got %zu writes)", g_write_count);
    CHECK(init_writes == 4, "idle: %u Z80 YM writes after the kick, want 4", init_writes);
  }
  {
    double per_frame = (double)(st.z80_tstates - before) / 300.0;
    printf("idle: 300 frames without a trap, %.1f T-states per frame (59736 expected),"
           " parks=%u loads=%u\n", per_frame, st.parks, st.image_loads);
    CHECK(per_frame > 59700 && per_frame < 59780, "idle: Z80 ran %.1f T per frame", per_frame);
  }
}

static int find_crossing_sample(uint32_t *address, uint32_t *length, unsigned *number)
{
  for (unsigned n = 1; n <= PCM_TABLE_COUNT; n++) {
    uint32_t a = be32(PCM_TABLE_ROM + (n - 1) * 16);
    uint32_t l = be32(PCM_TABLE_ROM + (n - 1) * 16 + 4);
    if (l > 0x8000u - (a & 0x7FFF) && l < 20000) {
      *address = a;
      *length = l;
      *number = n;
      return 1;
    }
  }
  return 0;
}

static void test_pcm_stream(void)
{
  uint32_t address = 0, length = 0, chunk, remaining;
  unsigned number = 0;
  uint8_t record[10];
  size_t dac = 0, wrong_bytes = 0, wrong_period = 0;
  int64_t last = -1, crossing_period = 0, before_crossing_period = 0;
  uint64_t banked_before;
  struct sound_stats st;

  if (!find_crossing_sample(&address, &length, &number)) {
    CHECK(0, "pcm: no descriptor crosses a bank");
    return;
  }
  chunk = 0x8000u - (address & 0x7FFF);
  if (chunk > length) chunk = length;
  remaining = length - chunk;
  record[0] = 1;
  record[1] = 0x80;
  record[2] = (uint8_t)((address >> 15) | 0x80);
  record[3] = (uint8_t)(((address & 0x7FFF) | 0x8000) >> 8);
  record[4] = (uint8_t)(address & 0xFF);
  record[5] = (uint8_t)(chunk >> 8);
  record[6] = (uint8_t)chunk;
  record[7] = (uint8_t)(remaining >> 16);
  record[8] = (uint8_t)(remaining >> 8);
  record[9] = (uint8_t)remaining;

  sound_get_stats(&st);
  banked_before = st.z80_banked_reads;
  g_write_count = 0;
  send_record((int64_t)g_frame * FRAME + 5000, 0x1FF4, record);
  run_frames(60 + length * DAC_PERIOD / FRAME);
  sound_get_stats(&st);
  CHECK(!g_record_overflow, "pcm: more than %d writes recorded", RECORD_CAPACITY);

  for (size_t i = 1; i < g_write_count && dac < length; i++) {
    const struct write_rec *w = &g_writes[i];
    uint32_t source = address + (uint32_t)dac;
    if (w->is_psg || w->who != SOUND_Z80 || w->port != 1) continue;
    if (g_writes[i - 1].port != 0 || g_writes[i - 1].value != 0x2A) continue;
    /* The driver reads the first byte after a bank crossing before it writes
       the new bank, so that byte comes from offset 0 of the old bank. */
    if (dac == chunk) source = address & ~0x7FFFu;
    if (w->value != (uint8_t)((g_rom[source] + 0x80u) >> 1)) {
      if (wrong_bytes < 4) printf("  byte %zu: %02X\n", dac, w->value);
      wrong_bytes++;
    }
    if (last >= 0 && dac + 1 == chunk) before_crossing_period = w->time - last;
    else if (last >= 0 && dac == chunk) crossing_period = w->time - last;
    else if (last >= 0 && w->time - last != DAC_PERIOD) {
      printf("  period before byte %zu: %" PRId64 " mclk\n", dac, w->time - last);
      wrong_period++;
    }
    last = w->time;
    dac++;
  }
  printf("pcm: sample %u at %06" PRIX32 " length %" PRIu32 " (%" PRIu32 " + %" PRIu32
         " across a bank): %zu DAC writes, %zu differ from the ROM, %zu periods not %d T"
         " (%d T loop + 2 window reads), crossing periods %" PRId64 " and %" PRId64
         " mclk, %" PRIu64 " banked reads\n",
         number, address, length, chunk, remaining, dac, wrong_bytes, wrong_period,
         DAC_PERIOD / 15, DAC_LOOP_T, before_crossing_period, crossing_period,
         st.z80_banked_reads - banked_before);
  CHECK(dac == length, "pcm: %zu DAC writes for a %" PRIu32 "-byte sample", dac, length);
  CHECK(wrong_bytes == 0, "pcm: %zu DAC bytes differ from (rom + 0x80) >> 1", wrong_bytes);
  CHECK(wrong_period == 0, "pcm: %zu DAC periods differ from 435 T", wrong_period);
  /* Pinned from the translated driver, not from the reference: level1 plays no
     single-slot sample across a bank.  The last byte of a chunk costs one
     window read (432 T); the crossing runs the chunk switch code. */
  CHECK(before_crossing_period == 432 * 15 && crossing_period == 14520,
        "pcm: crossing periods %" PRId64 " and %" PRId64 ", pinned 6480 and 14520",
        before_crossing_period, crossing_period);
}

/* ---- Replay of a reference capture, streamed ---- */

enum { EV_NONE, EV_BUSREQ, EV_RESET, EV_GRANT_READ, EV_RAM_WRITE, EV_RAM_READ,
       EV_YM_READ, EV_YM, EV_PSG };

struct ref_event {
  int64_t time;
  uint8_t kind;
  uint16_t addr;
  uint8_t value;
};

struct bus_reader {
  FILE *f;
  int capped;
  int bad;
  int64_t last_time;
  unsigned long long lines;
};

struct ym_reader {
  FILE *f;
  int want_z80;
  int64_t end_time;
};

static int bus_next(struct bus_reader *r, struct ref_event *e, const char *path)
{
  char line[256];

  while (fgets(line, sizeof line, r->f)) {
    long long time;
    unsigned addr, value, width;
    char rw;
    if (!strncmp(line, "capped", 6)) {
      r->capped = 1;
      return 0;
    }
    if (line[0] == '#' || sscanf(line, "%lld %x %x %c %u", &time, &addr, &value, &rw, &width) != 5)
      continue;
    r->lines++;
    r->last_time = time;
    e->time = time;
    e->addr = 0;
    e->value = 0;
    if (addr == 0xA11100 && rw == 'r') {
      e->kind = EV_GRANT_READ;
      e->value = (uint8_t)(value & 1);
    } else if ((addr == 0xA11100 || addr == 0xA11200) && width == 2) {
      e->kind = addr == 0xA11100 ? EV_BUSREQ : EV_RESET;
      e->value = (uint8_t)((value >> 8) & 1);
    } else if (addr >= 0xA00000 && addr < 0xA02000 && width == 1) {
      e->kind = rw == 'w' ? EV_RAM_WRITE : EV_RAM_READ;
      e->addr = (uint16_t)(addr & 0x1FFF);
      e->value = (uint8_t)value;
    } else if (addr >= 0xA04000 && addr < 0xA04004 && width == 1 && rw == 'r') {
      e->kind = EV_YM_READ;
      e->addr = (uint16_t)(addr & 0x7FFF);
      e->value = (uint8_t)value;
    } else if (addr >= 0xA04000 && addr < 0xA04004 && width == 1) {
      continue;
    } else {
      printf("replay: %s has an access this replay does not model: %s", path, line);
      r->bad = 1;
      return 0;
    }
    return 1;
  }
  return 0;
}

/* m68k lines become replay events; z80 lines are the expected Z80 writes. */
static int ym_next(struct ym_reader *r, struct ref_event *e, unsigned *is_psg)
{
  char line[256];

  while (fgets(line, sizeof line, r->f)) {
    long long time;
    char who[8], kind[8];
    unsigned a, b;
    int z80;
    if (sscanf(line, "end %lld", &time) == 1) {
      r->end_time = time;
      continue;
    }
    if (sscanf(line, "%lld ym %u %x %7s", &time, &a, &b, who) == 4) {
      z80 = strcmp(who, "z80") == 0;
      if (z80 != r->want_z80) continue;
      *e = (struct ref_event){ time, EV_YM, (uint16_t)a, (uint8_t)b };
      *is_psg = 0;
      return 1;
    }
    if (sscanf(line, "%lld %7s %x %7s", &time, kind, &a, who) == 4 && !strcmp(kind, "psg")) {
      z80 = strcmp(who, "z80") == 0;
      if (z80 != r->want_z80) continue;
      *e = (struct ref_event){ time, EV_PSG, 0, (uint8_t)a };
      *is_psg = 1;
      return 1;
    }
  }
  return 0;
}

struct delta_stats {
  uint64_t count;
  int64_t min, max;
  uint64_t below, above;
  uint32_t histogram[2 * DELTA_RANGE];
};

static void delta_add(struct delta_stats *d, int64_t delta)
{
  if (d->count == 0 || delta < d->min) d->min = delta;
  if (d->count == 0 || delta > d->max) d->max = delta;
  d->count++;
  if (delta < -DELTA_RANGE) d->below++;
  else if (delta >= DELTA_RANGE) d->above++;
  else d->histogram[delta + DELTA_RANGE]++;
}

static int64_t delta_quantile(const struct delta_stats *d, double q)
{
  uint64_t target = (uint64_t)(q * (double)(d->count - 1)), seen = d->below;

  if (target < seen) return d->min;
  for (int i = 0; i < 2 * DELTA_RANGE; i++) {
    seen += d->histogram[i];
    if (target < seen) return i - DELTA_RANGE;
  }
  return d->max;
}

/* The comparison state of one replay; static so that the 64 KiB of window and
   histogram never sit on the stack. */
static struct {
  struct ym_reader expect;
  struct ref_event next;
  int have_next;
  unsigned next_is_psg;
  int64_t cut;
  uint64_t ym_ours, ym_ref, psg_ours, psg_ref, mismatches, unexpected;
  int64_t first_mismatch_time;
  uint8_t first_ours[2], first_ref[2];
  struct delta_stats delta;
} g_cmp;

static void expect_advance(void)
{
  g_cmp.have_next = ym_next(&g_cmp.expect, &g_cmp.next, &g_cmp.next_is_psg) &&
                    g_cmp.next.time < g_cmp.cut;
}

static void compare_write(int64_t time, int is_psg, unsigned port, uint8_t value,
                          enum sound_source who)
{
  if (who != SOUND_Z80 || time >= g_cmp.cut) return;
  if (is_psg) g_cmp.psg_ours++;
  else g_cmp.ym_ours++;
  if (!g_cmp.have_next) {
    g_cmp.unexpected++;
    return;
  }
  if (g_cmp.next_is_psg) g_cmp.psg_ref++;
  else g_cmp.ym_ref++;
  if ((unsigned)is_psg != g_cmp.next_is_psg || (!is_psg && port != g_cmp.next.addr) ||
      value != g_cmp.next.value) {
    if (g_cmp.mismatches == 0) {
      g_cmp.first_mismatch_time = time;
      g_cmp.first_ours[0] = (uint8_t)port;
      g_cmp.first_ours[1] = value;
      g_cmp.first_ref[0] = (uint8_t)g_cmp.next.addr;
      g_cmp.first_ref[1] = g_cmp.next.value;
    }
    g_cmp.mismatches++;
  }
  delta_add(&g_cmp.delta, time - g_cmp.next.time);
  expect_advance();
}

/* Whole-run similarity of our 48 kHz output against the reference capture's
   audio, streamed: correlation at lags -64..64 from a 512-sample window, the
   level ratio at the best lag and the correlation of per-second RMS. */
static struct {
  FILE *f;
  unsigned channels;
  uint64_t ref_frames, ref_read, ours;
  int16_t ours_ring[AUDIO_RING], ref_ring[AUDIO_RING];
  double xy[2 * LAG + 1], yy[2 * LAG + 1], xx;
  double sec_ref, sec_ours, env_ref[MAX_SECONDS], env_ours[MAX_SECONDS];
  double ref_after_power_on, ours_total;
  size_t seconds;
} g_aud;

static int audio_open(const char *path)
{
  uint8_t header[12], chunk[8];

  memset(&g_aud, 0, sizeof g_aud);
  if (!(g_aud.f = fopen(path, "rb"))) return 0;
  if (fread(header, 1, 12, g_aud.f) != 12 || memcmp(header, "RIFF", 4) ||
      memcmp(header + 8, "WAVE", 4))
    goto fail;
  while (fread(chunk, 1, 8, g_aud.f) == 8) {
    uint32_t size = chunk[4] | (chunk[5] << 8) | (chunk[6] << 16) | ((uint32_t)chunk[7] << 24);
    if (!memcmp(chunk, "fmt ", 4)) {
      uint8_t fmt[16];
      if (size < 16 || fread(fmt, 1, 16, g_aud.f) != 16) goto fail;
      g_aud.channels = fmt[2] | (fmt[3] << 8);
      if ((fmt[4] | (fmt[5] << 8) | (fmt[6] << 16)) != SOUND_OUTPUT_RATE || fmt[14] != 16)
        goto fail;
      fseek(g_aud.f, (long)(size - 16 + (size & 1)), SEEK_CUR);
    } else if (!memcmp(chunk, "data", 4) && g_aud.channels) {
      g_aud.ref_frames = size / (2u * g_aud.channels);
      return 1;
    } else {
      fseek(g_aud.f, (long)(size + (size & 1)), SEEK_CUR);
    }
  }
fail:
  fclose(g_aud.f);
  g_aud.f = NULL;
  return 0;
}

static void audio_feed(const int16_t *stereo, size_t frames)
{
  for (size_t k = 0; k < frames && g_aud.f; k++) {
    uint64_t j = g_aud.ours++;
    int16_t pair[8];
    g_aud.ours_ring[j % AUDIO_RING] = stereo[2 * k];
    if (g_aud.ref_read < g_aud.ref_frames &&
        fread(pair, 2, g_aud.channels, g_aud.f) == g_aud.channels) {
      g_aud.ref_ring[g_aud.ref_read % AUDIO_RING] = pair[0];
      g_aud.ref_read++;
    }
    if (j >= 2 * LAG && j < g_aud.ref_read) {
      uint64_t i = j - LAG;
      double x = g_aud.ref_ring[i % AUDIO_RING];
      g_aud.xx += x * x;
      for (int lag = -LAG; lag <= LAG; lag++) {
        double y = g_aud.ours_ring[(i - (uint64_t)(int64_t)lag) % AUDIO_RING];
        g_aud.xy[lag + LAG] += x * y;
        g_aud.yy[lag + LAG] += y * y;
      }
    }
    if (j < g_aud.ref_read) {
      double x = g_aud.ref_ring[j % AUDIO_RING], y = stereo[2 * k];
      if (j >= REF_POWER_ON_FRAMES) g_aud.ref_after_power_on += x * x;
      g_aud.ours_total += y * y + (double)stereo[2 * k + 1] * stereo[2 * k + 1];
      g_aud.sec_ref += x * x;
      g_aud.sec_ours += y * y;
      if ((j + 1) % SOUND_OUTPUT_RATE == 0 && g_aud.seconds < MAX_SECONDS) {
        g_aud.env_ref[g_aud.seconds] = sqrt(g_aud.sec_ref / SOUND_OUTPUT_RATE);
        g_aud.env_ours[g_aud.seconds] = sqrt(g_aud.sec_ours / SOUND_OUTPUT_RATE);
        g_aud.seconds++;
        g_aud.sec_ref = g_aud.sec_ours = 0;
      }
    }
  }
}

static void audio_report(const char *path)
{
  double best = -2, best_ratio = 0, ma = 0, mb = 0, sab = 0, saa = 0, sbb = 0, env;
  int best_lag = 0;
  size_t n = g_aud.seconds;

  if (!g_aud.f) return;
  fclose(g_aud.f);
  g_aud.f = NULL;
  if (g_aud.ref_after_power_on == 0) {
    printf("  audio: %" PRIu64 " frames against %s: reference silent after its power-on"
           " click, ours %s\n",
           g_aud.ref_read < g_aud.ours ? g_aud.ref_read : g_aud.ours, path,
           g_aud.ours_total == 0 ? "silent" : "NOT silent");
    CHECK(g_aud.ours_total == 0, "audio: reference %s is silent, ours has energy %.0f", path,
          g_aud.ours_total);
    return;
  }
  for (int lag = -LAG; lag <= LAG; lag++) {
    double xy = g_aud.xy[lag + LAG], yy = g_aud.yy[lag + LAG];
    if (g_aud.xx > 0 && yy > 0 && xy / sqrt(g_aud.xx * yy) > best) {
      best = xy / sqrt(g_aud.xx * yy);
      best_ratio = sqrt(g_aud.xx / yy);
      best_lag = lag;
    }
  }
  for (size_t i = 0; i < n; i++) { ma += g_aud.env_ref[i]; mb += g_aud.env_ours[i]; }
  ma /= (double)(n ? n : 1);
  mb /= (double)(n ? n : 1);
  for (size_t i = 0; i < n; i++) {
    sab += (g_aud.env_ref[i] - ma) * (g_aud.env_ours[i] - mb);
    saa += (g_aud.env_ref[i] - ma) * (g_aud.env_ref[i] - ma);
    sbb += (g_aud.env_ours[i] - mb) * (g_aud.env_ours[i] - mb);
  }
  env = saa > 0 && sbb > 0 ? sab / sqrt(saa * sbb) : 0;
  printf("  audio: %" PRIu64 " frames against %s: correlation %.4f at lag %d,"
         " level %+.2f dB, per-second RMS correlation %.4f over %zu s\n",
         g_aud.ref_read < g_aud.ours ? g_aud.ref_read : g_aud.ours, path, best, best_lag,
         20 * log10(best_ratio), env, n);
  CHECK(best >= 0.95, "audio: correlation %.4f with %s", best, path);
  CHECK(fabs(20 * log10(best_ratio)) <= 0.5, "audio: level %+.2f dB from %s",
        20 * log10(best_ratio), path);
  CHECK(env >= 0.99, "audio: per-second RMS correlation %.4f with %s", env, path);
}

static double cpu_seconds(void)
{
  struct timespec ts;
  clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ts);
  return (double)ts.tv_sec + ts.tv_nsec * 1e-9;
}

enum replay_status { NOT_REPLAYED, REPLAYED_FULL, REPLAYED_TO_CAP, REPLAYED_TO_FRAME_170 };

#define LAST_FULLY_LOGGED_FRAME 170

struct replay_summary {
  enum replay_status status;
  unsigned frames, total_frames;
  uint64_t z80_writes, mismatches, hash;
  double ms_per_frame;
};


static void replay(const char *dir, const char *wav, const char *log, int compare_audio,
                   struct replay_summary *out)
{
  char bus_path[1024], ym_path[1024], wav_path[1024];
  struct bus_reader bus = { 0 };
  struct ym_reader m68k = { 0 };
  struct ref_event be, ye;
  int have_bus, have_ym, capped;
  unsigned ye_psg = 0;
  const char *limit_note = "";
  enum replay_status status;
  size_t grant_reads = 0, grant_mismatch = 0, status_reads = 0, status_mismatch = 0;
  size_t ram_reads = 0, ram_mismatch = 0, late_kicks = 0;
  unsigned frames;
  int64_t end_time, cut;
  double t0, t1;
  struct sound_stats st;

  memset(out, 0, sizeof *out);
  snprintf(bus_path, sizeof bus_path, "%s/z80_bus.log", dir);
  snprintf(ym_path, sizeof ym_path, "%s/ym.log", dir);
  snprintf(wav_path, sizeof wav_path, "%s/audio.wav", dir);

  /* Pass 1, streamed: the capture's end and, for a capped bus log, the time
     up to which it is complete. */
  if (!(bus.f = fopen(bus_path, "r")) || !(m68k.f = fopen(ym_path, "r"))) {
    printf("replay %s: no z80_bus.log or ym.log\n", dir);
    if (bus.f) fclose(bus.f);
    return;
  }
  while (bus_next(&bus, &be, bus_path))
    if (be.kind == EV_RAM_WRITE && be.addr == 0x1FFE &&
        be.time >= (int64_t)(LAST_FULLY_LOGGED_FRAME + 1) * FRAME)
      late_kicks++;
  while (ym_next(&m68k, &ye, &ye_psg)) {}
  end_time = m68k.end_time;
  capped = bus.capped;
  fclose(bus.f);
  fclose(m68k.f);
  if (bus.bad) return;
  if (!end_time) {
    printf("replay %s: ym.log has no end marker, skipped\n", dir);
    return;
  }
  out->total_frames = (unsigned)(end_time / FRAME);
  frames = out->total_frames;
  status = REPLAYED_FULL;
  if (capped) {
    /* ref_sound_capture.md 9: the bus log stops after 200000 lines; every
       68000 access up to the last logged one is present, so the replay is
       exact up to the frame that contains it. */
    frames = (unsigned)(bus.last_time / FRAME);
    if (frames > out->total_frames) frames = out->total_frames;
    status = REPLAYED_TO_CAP;
    limit_note = " (bus log capped at 200000 lines: replayed up to the frame of its last access)";
  }
  if (!late_kicks && frames > LAST_FULLY_LOGGED_FRAME + 1) {
    /* Captures made before the mailbox logging hold every 68000 Z80 RAM access
       only through frame 170 (ref_sound_capture.md 9); later commands are
       missing, so the replay is exact only up to there. */
    frames = LAST_FULLY_LOGGED_FRAME + 1;
    status = REPLAYED_TO_FRAME_170;
    limit_note = " (capture older than the mailbox logging: replayed through frame 170)";
  }
  cut = (int64_t)frames * FRAME;
  out->frames = frames;

  memset(&g_cmp, 0, sizeof g_cmp);
  g_cmp.cut = cut;
  g_cmp.expect.want_z80 = 1;
  if (!(g_cmp.expect.f = fopen(ym_path, "r"))) return;
  expect_advance();
  memset(&bus, 0, sizeof bus);
  memset(&m68k, 0, sizeof m68k);
  bus.f = fopen(bus_path, "r");
  m68k.f = fopen(ym_path, "r");
  if (!bus.f || !m68k.f) {
    printf("FAIL replay %s: cannot reopen the capture\n", dir);
    g_failed++;
    return;
  }

  sound_reset();
  if (wav) sound_wav_open(wav);
  if (log) sound_log_open(log);
  sound_set_write_hook(compare_write);
  g_sink = NULL;
  if (compare_audio && audio_open(wav_path)) g_sink = audio_feed;
  g_frame = 0;
  have_bus = bus_next(&bus, &be, bus_path);
  have_ym = ym_next(&m68k, &ye, &ye_psg);
  t0 = cpu_seconds();
  for (;;) {
    const struct ref_event *e;
    if (have_bus && (!have_ym || be.time <= ye.time)) e = &be;
    else if (have_ym) e = &ye;
    else break;
    if (e->time >= cut) break;
    while (e->time >= (int64_t)(g_frame + 1) * FRAME) run_frames(1);
    switch (e->kind) {
      case EV_BUSREQ: sound_bus_request(e->value, e->time); break;
      case EV_RESET: sound_reset_line(e->value, e->time); break;
      case EV_GRANT_READ:
        grant_reads++;
        if ((sound_bus_granted() ? 0 : 1) != e->value) grant_mismatch++;
        break;
      case EV_RAM_WRITE: sound_m68k_write(e->addr, e->value, e->time); break;
      case EV_RAM_READ:
        ram_reads++;
        if (sound_m68k_read(e->addr, e->time) != e->value) ram_mismatch++;
        break;
      case EV_YM_READ:
        status_reads++;
        if (sound_m68k_read(e->addr, e->time) != e->value) {
          if (status_mismatch < 4)
            printf("  YM read %04X at %" PRId64 ": %02X, reference %02X\n", e->addr, e->time,
                   sound_m68k_read(e->addr, e->time), e->value);
          status_mismatch++;
        }
        break;
      case EV_YM: sound_m68k_write((uint16_t)(0x4000 + e->addr), e->value, e->time); break;
      default: sound_psg_write(e->value, e->time); break;
    }
    if (e == &be) have_bus = bus_next(&bus, &be, bus_path);
    else have_ym = ym_next(&m68k, &ye, &ye_psg);
  }
  run_to_frame(frames);
  t1 = cpu_seconds();
  fclose(bus.f);
  fclose(m68k.f);
  if (log) sound_log_close();
  if (wav) sound_wav_close();
  sound_set_write_hook(NULL);
  sound_get_stats(&st);
  while (g_cmp.have_next) {
    if (g_cmp.next_is_psg) g_cmp.psg_ref++;
    else g_cmp.ym_ref++;
    expect_advance();
  }
  fclose(g_cmp.expect.f);

  out->status = status;
  out->z80_writes = g_cmp.ym_ours + g_cmp.psg_ours;
  out->mismatches = g_cmp.mismatches;
  out->hash = sound_output_hash();
  out->ms_per_frame = (t1 - t0) * 1000.0 / (frames ? frames : 1);

  printf("replay %s: %u of %u frames%s; Z80 YM writes ours=%" PRIu64 " reference=%" PRIu64
         ", Z80 PSG writes ours=%" PRIu64 " reference=%" PRIu64 ", differing=%" PRIu64,
         dir, frames, out->total_frames, limit_note,
         g_cmp.ym_ours, g_cmp.ym_ref, g_cmp.psg_ours, g_cmp.psg_ref, g_cmp.mismatches);
  if (g_cmp.mismatches)
    printf(" (first at %" PRId64 ": ours %u/%02X, reference %u/%02X)",
           g_cmp.first_mismatch_time, g_cmp.first_ours[0], g_cmp.first_ours[1],
           g_cmp.first_ref[0], g_cmp.first_ref[1]);
  printf("\n");
  if (g_cmp.delta.count)
    printf("  time ours-reference: min %" PRId64 " median %" PRId64 " p99 %" PRId64
           " max %" PRId64 " mclk\n", g_cmp.delta.min, delta_quantile(&g_cmp.delta, 0.5),
           delta_quantile(&g_cmp.delta, 0.99), g_cmp.delta.max);
  printf("  68000 reads: YM status %zu (%zu differ), bus grant %zu (%zu differ),"
         " Z80 RAM %zu (%zu differ); parks %u, driver loads %u\n",
         status_reads, status_mismatch, grant_reads, grant_mismatch, ram_reads,
         ram_mismatch, st.parks, st.image_loads);
  printf("  DAC writes %" PRIu64 ", output %" PRIu64 " frames at 48 kHz, dropped %" PRIu64
         "; cost %.3f ms per frame (Z80 %.1f M T-states, FM, PSG, mixer%s)\n",
         st.dac_writes, st.output_frames, st.dropped_samples, out->ms_per_frame,
         st.z80_tstates / 1e6, wav ? ", WAV" : "");
  CHECK(status_mismatch == 0, "replay %s: %zu of %zu YM status reads differ", dir,
        status_mismatch, status_reads);
  CHECK(grant_mismatch == 0, "replay %s: %zu of %zu bus grant reads differ", dir,
        grant_mismatch, grant_reads);
  CHECK(ram_mismatch == 0, "replay %s: %zu of %zu Z80 RAM reads differ", dir, ram_mismatch,
        ram_reads);
  CHECK(g_cmp.ym_ours == g_cmp.ym_ref && g_cmp.psg_ours == g_cmp.psg_ref &&
        g_cmp.unexpected == 0,
        "replay %s: Z80 writes ours %" PRIu64 "+%" PRIu64 ", reference %" PRIu64 "+%" PRIu64,
        dir, g_cmp.ym_ours, g_cmp.psg_ours, g_cmp.ym_ref, g_cmp.psg_ref);
  CHECK(g_cmp.mismatches == 0, "replay %s: %" PRIu64 " Z80 writes differ in port or value",
        dir, g_cmp.mismatches);
  CHECK(g_cmp.delta.count == 0 || (g_cmp.delta.min == 0 && g_cmp.delta.max == 0),
        "replay %s: Z80 write times differ from the reference by %" PRId64 "..%" PRId64
        " mclk", dir, g_cmp.delta.min, g_cmp.delta.max);
  CHECK(st.dropped_samples == 0, "replay %s: %" PRIu64 " samples dropped", dir,
        st.dropped_samples);
  if (g_sink) audio_report(wav_path);
  g_sink = NULL;
}

static long peak_rss_kib(void)
{
  struct rusage ru;
  getrusage(RUSAGE_SELF, &ru);
  return ru.ru_maxrss;
}

static int name_cmp(const void *a, const void *b)
{
  return strcmp(*(char *const *)a, *(char *const *)b);
}

static size_t list_captures(const char *root, char **names, size_t max)
{
  DIR *d = opendir(root);
  struct dirent *ent;
  size_t n = 0;

  if (!d) return 0;
  while ((ent = readdir(d)) && n < max) {
    char path[1024];
    FILE *f;
    if (ent->d_name[0] == '.') continue;
    snprintf(path, sizeof path, "%s/%s/z80_bus.log", root, ent->d_name);
    if (!(f = fopen(path, "r"))) continue;
    fclose(f);
    names[n++] = strdup(ent->d_name);
  }
  closedir(d);
  qsort(names, n, sizeof *names, name_cmp);
  return n;
}

int main(int argc, char **argv)
{
  const char *rom = "rom/ristar.md", *root = NULL, *wav = NULL, *log = NULL;
  const char *only = NULL, *wav_for = "level1";
  uint64_t first, second, combined = 0xcbf29ce484222325ull;
  char *names[MAX_CAPTURES];
  size_t count = 0, full = 0, to_cap = 0, to_frame_170 = 0, skipped = 0;
  uint64_t frames = 0, writes = 0, differing = 0;
  double worst_ms = 0;

  for (int i = 1; i + 1 < argc; i += 2) {
    if (!strcmp(argv[i], "--rom")) rom = argv[i + 1];
    else if (!strcmp(argv[i], "--captures")) root = argv[i + 1];
    else if (!strcmp(argv[i], "--only")) only = argv[i + 1];
    else if (!strcmp(argv[i], "--wav")) wav = argv[i + 1];
    else if (!strcmp(argv[i], "--log")) log = argv[i + 1];
    else if (!strcmp(argv[i], "--wav-for")) wav_for = argv[i + 1];
  }
  if (!load_rom(rom)) {
    printf("FAIL: check-sound cannot read %s\n", rom);
    return 1;
  }
  if (!sound_init(g_rom, g_rom_size)) {
    printf("FAIL: check-sound sound_init\n");
    return 1;
  }
  sound_set_write_hook(record_write);
  test_boot_and_idle();
  test_pcm_stream();
  first = sound_output_hash();
  sound_reset();
  g_write_count = 0;
  test_boot_and_idle();
  test_pcm_stream();
  second = sound_output_hash();
  CHECK(first == second, "determinism: hash %016" PRIx64 " then %016" PRIx64, first, second);
  sound_set_write_hook(NULL);

  if (root) count = list_captures(root, names, MAX_CAPTURES);
  for (size_t i = 0; i < count; i++) {
    char dir[1024];
    struct replay_summary a, b;
    int is_wav = !strcmp(names[i], wav_for);
    if (only && strcmp(names[i], only)) continue;
    snprintf(dir, sizeof dir, "%s/%s", root, names[i]);
    replay(dir, is_wav ? wav : NULL, is_wav ? log : NULL, 1, &a);
    if (!a.status) {
      skipped++;
      continue;
    }
    replay(dir, NULL, NULL, 0, &b);
    CHECK(a.hash == b.hash, "replay %s determinism: hash %016" PRIx64 " then %016" PRIx64,
          dir, a.hash, b.hash);
    printf("  output hash %016" PRIx64 " (twice)\n", a.hash);
    combined = (combined ^ a.hash) * 0x100000001b3ull;
    if (a.status == REPLAYED_FULL) full++;
    else if (a.status == REPLAYED_TO_CAP) to_cap++;
    else to_frame_170++;
    frames += a.frames;
    writes += a.z80_writes;
    differing += a.mismatches;
    if (a.ms_per_frame > worst_ms) worst_ms = a.ms_per_frame;
  }
  for (size_t i = 0; i < count; i++) free(names[i]);
  sound_shutdown();
  printf("peak resident size %ld KiB\n", peak_rss_kib());
  if (g_failed) {
    printf("FAIL: check-sound %d failed\n", g_failed);
    return 1;
  }
  printf("PASS: check-sound replays=%zu full + %zu to the bus-log cap + %zu through frame 170"
         " (%zu skipped),"
         " frames=%" PRIu64 " z80_writes=%" PRIu64 " differing=%" PRIu64
         " worst=%.3fms/frame peak_rss=%ldKiB hash=%016" PRIx64 "\n",
         full, to_cap, to_frame_170, skipped, frames, writes, differing, worst_ms, peak_rss_kib(),
         (full + to_cap + to_frame_170) ? combined : first);
  return 0;
}
