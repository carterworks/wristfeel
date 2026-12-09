#include "ym2612.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define MCLK 53693175.0
#define SAMPLE_RATE (MCLK / 1008.0)
#define PI 3.14159265358979323846

static int g_case;
static int g_fail;

static void ok(int condition, const char *name)
{
  g_case++;
  if (condition) {
    printf("ok %d %s\n", g_case, name);
  } else {
    printf("FAIL %d %s\n", g_case, name);
    g_fail++;
  }
}

static void ok_close(int condition, const char *name, double got, double want)
{
  g_case++;
  if (condition) {
    printf("ok %d %s (got %.6g want %.6g)\n", g_case, name, got, want);
  } else {
    printf("FAIL %d %s (got %.6g want %.6g)\n", g_case, name, got, want);
    g_fail++;
  }
}

static void wr(struct ym2612 *ym, unsigned port, uint8_t reg, uint8_t value,
               uint64_t now)
{
  ym2612_write(ym, port, reg, now);
  ym2612_write(ym, port + 1, value, now + 20);
}

static void op_regs(struct ym2612 *ym, unsigned part, unsigned channel,
                    unsigned slot, unsigned dt, unsigned mul, unsigned tl,
                    unsigned ksr, unsigned ar, unsigned am, unsigned dr,
                    unsigned sr, unsigned sl, unsigned rr, uint64_t now)
{
  wr(ym, part * 2, (uint8_t)(0x30 + 4 * slot + channel), (uint8_t)((dt << 4) | mul), now);
  wr(ym, part * 2, (uint8_t)(0x40 + 4 * slot + channel), (uint8_t)tl, now);
  wr(ym, part * 2, (uint8_t)(0x50 + 4 * slot + channel), (uint8_t)((ksr << 6) | ar), now);
  wr(ym, part * 2, (uint8_t)(0x60 + 4 * slot + channel), (uint8_t)((am << 7) | dr), now);
  wr(ym, part * 2, (uint8_t)(0x70 + 4 * slot + channel), (uint8_t)sr, now);
  wr(ym, part * 2, (uint8_t)(0x80 + 4 * slot + channel), (uint8_t)((sl << 4) | rr), now);
}

static void freq_regs(struct ym2612 *ym, unsigned part, unsigned channel,
                      unsigned fnum, unsigned block, uint64_t now)
{
  wr(ym, part * 2, (uint8_t)(0xA0 + channel), (uint8_t)(fnum & 0xFF), now);
  wr(ym, part * 2, (uint8_t)(0xA4 + channel),
     (uint8_t)((block << 3) | ((fnum >> 8) & 7)), now);
}

static void ctrl_regs(struct ym2612 *ym, unsigned part, unsigned channel,
                      unsigned fb, unsigned algo, unsigned pan, uint64_t now)
{
  wr(ym, part * 2, (uint8_t)(0xB0 + channel), (uint8_t)((fb << 3) | algo), now);
  wr(ym, part * 2, (uint8_t)(0xB4 + channel), (uint8_t)pan, now);
}

static size_t render(struct ym2612 *ym, uint64_t from, size_t count, int16_t *buf)
{
  uint64_t to = from + (uint64_t)count * YM2612_MCLK_PER_SAMPLE;
  size_t got = 0;

  while (got < count) {
    size_t n = ym2612_run_until(ym, to, buf + 2 * got, count - got);
    if (n == 0) return got;
    got += n;
  }
  return got;
}

static uint64_t hash_samples(const int16_t *buf, size_t count)
{
  uint64_t h = 1469598103934665603ull;
  size_t i;

  for (i = 0; i < count * 2; i++) {
    uint16_t v = (uint16_t)buf[i];
    h ^= (uint64_t)(v & 0xFF);
    h *= 1099511628211ull;
    h ^= (uint64_t)(v >> 8);
    h *= 1099511628211ull;
  }
  return h;
}

static int peak(const int16_t *buf, size_t count)
{
  int p = 0;
  size_t i;

  for (i = 0; i < count * 2; i++) {
    int v = buf[i] < 0 ? -buf[i] : buf[i];
    if (v > p) p = v;
  }
  return p;
}

static double measure_frequency(const int16_t *buf, size_t count)
{
  size_t i;
  int previous = 0;
  int crossings = 0;
  double first = 0.0, last = 0.0;

  for (i = 0; i < count; i++) {
    int v = buf[2 * i];
    if (previous <= 0 && v > 0) {
      if (crossings == 0) first = (double)i;
      last = (double)i;
      crossings++;
    }
    previous = v;
  }
  if (crossings < 2) return 0.0;
  return (crossings - 1) * SAMPLE_RATE / (last - first);
}

static double windowed_tone(const int16_t *buf, size_t count, double freq)
{
  double re = 0.0, im = 0.0, sum = 0.0;
  size_t i;

  for (i = 0; i < count; i++) {
    double w = 0.5 - 0.5 * cos(2.0 * PI * (double)i / (double)(count - 1));
    double a = 2.0 * PI * freq * (double)i / SAMPLE_RATE;
    re += buf[2 * i] * w * cos(a);
    im -= buf[2 * i] * w * sin(a);
    sum += w;
  }
  return 2.0 * sqrt(re * re + im * im) / sum;
}

static void setup_alg7_note(struct ym2612 *ym, unsigned fnum, unsigned block,
                            unsigned mul, unsigned tl, unsigned ar, unsigned dr,
                            unsigned sr, unsigned sl, unsigned rr, uint64_t now)
{
  op_regs(ym, 0, 0, 0, 0, mul, tl, 0, ar, 0, dr, sr, sl, rr, now);
  freq_regs(ym, 0, 0, fnum, block, now);
  ctrl_regs(ym, 0, 0, 0, 7, 0xC0, now);
  wr(ym, 0, 0x28, 0x10, now);
}

static void setup_four_op_patch(struct ym2612 *ym, unsigned channel, unsigned fnum,
                                unsigned block, unsigned algo, unsigned fb,
                                uint64_t now)
{
  static const unsigned tl[4] = { 0, 16, 8, 24 };
  unsigned slot;

  for (slot = 0; slot < 4; slot++)
    op_regs(ym, 0, channel, slot, 0, 1, tl[slot], 0, 31, 0, 10, 5, 4, 8, now);
  freq_regs(ym, 0, channel, fnum, block, now);
  ctrl_regs(ym, 0, channel, fb, algo, 0xC0, now);
  wr(ym, 0, 0x28, (uint8_t)(0xF0 | channel), now);
}

/* rate table exactly as documented in docs/hw/ym2612_spec.md section 3.4 */
static const uint8_t doc_pattern[4][8] = {
  { 0, 1, 0, 1, 0, 1, 0, 1 },
  { 0, 1, 0, 1, 1, 1, 0, 1 },
  { 0, 1, 1, 1, 0, 1, 1, 1 },
  { 0, 1, 1, 1, 1, 1, 1, 1 }
};
static const uint8_t doc_fast[4][8] = {
  { 1, 1, 1, 1, 1, 1, 1, 1 },
  { 1, 1, 1, 2, 1, 1, 1, 2 },
  { 1, 2, 1, 2, 1, 2, 1, 2 },
  { 1, 2, 2, 2, 1, 2, 2, 2 }
};

static int doc_rate_shift(int rate)
{
  return rate < 48 ? 11 - (rate >> 2) : 0;
}

static int doc_rate_inc(int rate, int slot)
{
  if (rate < 48) return doc_pattern[rate & 3][slot];
  if (rate < 60) return (1 << ((rate - 48) >> 2)) * doc_fast[rate & 3][slot];
  return 8;
}

static int doc_kcode(unsigned fnum, unsigned block)
{
  static const uint8_t top4[16] = { 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 3 };
  return (int)((block << 2) | top4[(fnum >> 7) & 15]);
}

static double expected_linear_samples(int base_rate, int ks, int units)
{
  int ksr = doc_kcode(1082, 4) >> (3 - ks);
  int rate = base_rate + ksr;
  int shift, att = 0, ticks = 0;

  if (rate > 63) rate = 63;
  shift = doc_rate_shift(rate);
  while (att < units && ticks < 4000000) {
    ticks++;
    if ((ticks & ((1 << shift) - 1)) == 0) att += doc_rate_inc(rate, (ticks >> shift) & 7);
  }
  return ticks * 3.0;
}

static double expected_attack_samples(int ar, int ks)
{
  int rate = 2 * ar + (doc_kcode(1082, 4) >> (3 - ks));
  int shift, att = 1023, ticks = 0;

  if (rate > 63) rate = 63;
  shift = doc_rate_shift(rate);
  while (att > 0 && ticks < 4000000) {
    ticks++;
    if ((ticks & ((1 << shift) - 1)) == 0) {
      int inc = doc_rate_inc(rate, (ticks >> shift) & 7);
      att += ((~att) * inc) >> 4;
    }
  }
  return ticks * 3.0;
}

static void test_silence(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(2000 * 2 * sizeof *buf);
  size_t i;
  int silent = 1;

  ym2612_reset(ym);
  ok(render(ym, 0, 2000, buf) == 2000, "silence: rendered 2000 samples");
  for (i = 0; i < 2000 * 2; i++)
    if (buf[i] != 0) silent = 0;
  ok(silent, "silence after reset is exactly zero");
  free(buf);
  free(ym);
}

static void test_frequency(void)
{
  static const unsigned pairs[6][2] = {
    { 1082, 4 }, { 1000, 3 }, { 900, 5 }, { 700, 2 }, { 600, 6 }, { 400, 1 }
  };
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(32768 * 2 * sizeof *buf);
  unsigned p;

  for (p = 0; p < 6; p++) {
    unsigned fnum = pairs[p][0], block = pairs[p][1];
    double increment = (double)((fnum << block) >> 1);
    double want = increment * SAMPLE_RATE / 1048576.0;
    double got;
    char name[96];

    ym2612_reset(ym);
    setup_alg7_note(ym, fnum, block, 1, 0, 31, 0, 0, 0, 15, 0);
    render(ym, 0, 32768, buf);
    got = measure_frequency(buf, 32768);
    snprintf(name, sizeof name, "fundamental (0.5%%) fnum=%u block=%u", fnum, block);
    ok_close(fabs(got - want) <= 0.005 * want, name, got, want);
  }
  free(buf);
  free(ym);
}

static void test_harmonics(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(8192 * 2 * sizeof *buf);
  double increment = (double)((1082 << 4) >> 1);
  double f0 = increment * SAMPLE_RATE / 1048576.0;
  double fundamental, harmonics = 0.0;
  int h;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 8192, buf);
  fundamental = windowed_tone(buf, 8192, f0);
  for (h = 2; h <= 9; h++) {
    double a = windowed_tone(buf, 8192, f0 * h);
    harmonics += a * a;
  }
  harmonics = sqrt(harmonics);
  /* The log-sine table quantises attenuation to 1/256 octave, i.e. at most
     2^(1/512)-1 = 0.14% amplitude error (-57 dB), and the Hann window keeps
     spectral leakage below -60 dB over this window.  A -40 dB threshold is
     therefore well clear of the table while still rejecting a triangle
     (-19 dB) or a square (-14 dB) wave. */
  ok_close(fundamental > 1000.0 && harmonics / fundamental < 0.01,
           "single operator spectrum: harmonics < -40 dB", harmonics / fundamental, 0.0);
  free(buf);
  free(ym);
}

static void test_multiple(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(32768 * 2 * sizeof *buf);
  double f1, f2;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 32768, buf);
  f1 = measure_frequency(buf, 32768);

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 2, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 32768, buf);
  f2 = measure_frequency(buf, 32768);

  ok_close(fabs(f2 / f1 - 2.0) < 0.005, "doubling multiple doubles frequency (0.5%)", f2 / f1, 2.0);
  free(buf);
  free(ym);
}

static void test_total_level(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(16384 * 2 * sizeof *buf);
  int p0, p8;
  double db;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 16384, buf);
  p0 = peak(buf, 16384);

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 8, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 16384, buf);
  p8 = peak(buf, 16384);

  db = 20.0 * log10((double)p0 / (double)p8);
  ok_close(fabs(db - 6.0206) < 0.5, "total level +8 is 6 dB quieter (0.5 dB)", db, 6.0206);
  free(buf);
  free(ym);
}

static void test_envelope(void)
{
  static const unsigned decay_rates[3] = { 5, 10, 15 };
  static const unsigned release_rates[3] = { 15, 5, 0 };
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t buf[256];
  unsigned r;
  char name[96];

  for (r = 0; r < 3; r++) {
    uint64_t now = 0;
    unsigned samples = 0;
    ym2612_reset(ym);
    op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 0, decay_rates[r], 0, 15, 15, now);
    freq_regs(ym, 0, 0, 1082, 4, now);
    ctrl_regs(ym, 0, 0, 0, 7, 0xC0, now);
    wr(ym, 0, 0x28, 0x10, now);
    render(ym, now, 2, buf);
    now += 2 * YM2612_MCLK_PER_SAMPLE;
    samples = 2;
    while (ym->op[0][0].state == YM2612_ENV_DECAY && samples < 4000000) {
      render(ym, now, 1, buf);
      now += YM2612_MCLK_PER_SAMPLE;
      samples++;
    }
    {
      double want = expected_linear_samples(2 * (int)decay_rates[r], 0, 992);
      snprintf(name, sizeof name, "decay DR=%u time (10%%)", decay_rates[r]);
      ok_close(fabs((double)samples - want) <= 0.1 * want, name, (double)samples, want);
    }
  }

  for (r = 0; r < 3; r++) {
    uint64_t now = 0;
    unsigned samples = 0;
    ym2612_reset(ym);
    op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 0, 0, 0, 0, release_rates[r], now);
    freq_regs(ym, 0, 0, 1082, 4, now);
    ctrl_regs(ym, 0, 0, 0, 7, 0xC0, now);
    wr(ym, 0, 0x28, 0x10, now);
    render(ym, now, 100, buf);
    now += 100 * YM2612_MCLK_PER_SAMPLE;
    wr(ym, 0, 0x28, 0x00, now);
    render(ym, now, 2, buf);
    now += 2 * YM2612_MCLK_PER_SAMPLE;
    samples = 2;
    while (ym->op[0][0].state == YM2612_ENV_RELEASE && samples < 8000000) {
      render(ym, now, 1, buf);
      now += YM2612_MCLK_PER_SAMPLE;
      samples++;
    }
    {
      double want = expected_linear_samples(4 * (int)release_rates[r] + 2, 0, 1023);
      snprintf(name, sizeof name, "release RR=%u time (10%%)", release_rates[r]);
      ok_close(fabs((double)samples - want) <= 0.1 * want, name, (double)samples, want);
    }
  }

  {
    static const unsigned attack_rates[3] = { 15, 10, 5 };
    for (r = 0; r < 3; r++) {
      uint64_t now = 0;
      unsigned samples = 0;
      double want = expected_attack_samples((int)attack_rates[r], 0);
      ym2612_reset(ym);
      op_regs(ym, 0, 0, 0, 0, 1, 0, 0, attack_rates[r], 0, 15, 0, 0, 15, now);
      freq_regs(ym, 0, 0, 1082, 4, now);
      ctrl_regs(ym, 0, 0, 0, 7, 0xC0, now);
      wr(ym, 0, 0x28, 0x10, now);
      render(ym, now, 2, buf);
      now += 2 * YM2612_MCLK_PER_SAMPLE;
      samples = 2;
      while (ym->op[0][0].state == YM2612_ENV_ATTACK && samples < 8000000) {
        render(ym, now, 1, buf);
        now += YM2612_MCLK_PER_SAMPLE;
        samples++;
      }
      snprintf(name, sizeof name, "attack AR=%u time (10%%)", attack_rates[r]);
      ok_close(fabs((double)samples - want) <= 0.1 * want, name, (double)samples, want);
    }
  }
  free(ym);
}

static void test_key_off_silence(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(16384 * 2 * sizeof *buf);
  int16_t *tail;
  uint64_t now = 0;
  int silent = 1;
  size_t i;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 0, 0x28, 0x10, now);
  render(ym, now, 4096, buf);
  now += 4096 * YM2612_MCLK_PER_SAMPLE;
  wr(ym, 0, 0x28, 0x00, now);
  render(ym, now, 4096, buf);
  tail = buf + 2 * 3000;
  for (i = 0; i < 1096 * 2; i++)
    if (tail[i] != 0) silent = 0;
  ok(silent, "key-off leads to exact silence");
  free(buf);
  free(ym);
}

static void test_algorithms(void)
{
  /* Regression pins (FNV-1a over int16 samples), taken when all eight
     algo*_ vectors were bit-exact against the reference in ./dev ym-compare.
     A change means the audible output changed and must be re-verified there. */
  static const uint64_t pins[8] = {
    0x00ccdb1f4df3816bull, 0x124db9d58ed1c1e7ull, 0x65cb3165453a7a83ull,
    0xaa33907f9aa2bc2full, 0x6aa236a7f27e5ae7ull, 0xa443db0386ec4e07ull,
    0x7de6752816c6dcf3ull, 0xbde98cdd445796c3ull
  };
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(8192 * 2 * sizeof *buf);
  unsigned a;

  for (a = 0; a < 8; a++) {
    uint64_t h;
    char name[96];
    ym2612_reset(ym);
    setup_four_op_patch(ym, 0, 1082, 4, a, a == 0 ? 0 : 4, 0);
    render(ym, 0, 8192, buf);
    h = hash_samples(buf, 8192);
    snprintf(name, sizeof name, "algorithm %u non-silent, hash pinned %016llx", a,
             (unsigned long long)h);
    ok(peak(buf, 8192) > 100 && h == pins[a], name);
  }
  free(buf);
  free(ym);
}

static void test_dac(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t buf[8];

  ym2612_reset(ym);
  wr(ym, 0, 0x2B, 0x80, 0);
  wr(ym, 0, 0x2A, 0xC0, 0);
  render(ym, 0, 2, buf);
  ok(buf[2] == 4096 && buf[3] == 4096, "DAC 0xC0 is +4096 on both sides");

  wr(ym, 0, 0x2A, 0x40, 2 * YM2612_MCLK_PER_SAMPLE);
  render(ym, 2 * YM2612_MCLK_PER_SAMPLE, 2, buf);
  ok(buf[2] == -4096 && buf[3] == -4096, "DAC 0x40 is -4096 on both sides");

  wr(ym, 2, 0xB6, 0x80, 4 * YM2612_MCLK_PER_SAMPLE);
  wr(ym, 0, 0x2A, 0xC0, 4 * YM2612_MCLK_PER_SAMPLE);
  render(ym, 4 * YM2612_MCLK_PER_SAMPLE, 2, buf);
  ok(buf[2] == 4096 && buf[3] == 0, "DAC follows channel 6 panning (left only)");

  wr(ym, 2, 0xB6, 0x00, 6 * YM2612_MCLK_PER_SAMPLE);
  render(ym, 6 * YM2612_MCLK_PER_SAMPLE, 2, buf);
  ok(buf[2] == 0 && buf[3] == 0, "DAC is muted by the pan mask");
  free(ym);
}

static void test_timers(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);

  ym2612_reset(ym);
  wr(ym, 0, 0x24, 0x00, 0);
  wr(ym, 0, 0x25, 0x00, 0);
  wr(ym, 0, 0x27, 0x00, 0);
  ym2612_write(ym, 0, 0x27, 200);
  ym2612_write(ym, 1, 0x05, 240);

  ok((ym2612_read_status(ym, 33263) & 3) == 0x00, "timer A: no flag before first overflow");
  ok((ym2612_read_status(ym, 1032192) & 3) == 0x00,
     "timer A: no flag at 1024-sample boundary");
  ok((ym2612_read_status(ym, 1032193) & 3) == 0x01, "timer A: overflow at 1024 samples");

  ym2612_write(ym, 0, 0x27, 1100040);
  ym2612_write(ym, 1, 0x14, 1100040);
  ym2612_write(ym, 0, 0x27, 1100200);
  ym2612_write(ym, 1, 0x05, 1100240);
  ok((ym2612_read_status(ym, 1140000) & 3) == 0x00, "timer A: flag cleared");
  ok((ym2612_read_status(ym, 2132928) & 3) == 0x01,
     "timer A: second overflow after reload");

  ym2612_reset(ym);
  wr(ym, 0, 0x26, 0x00, 0);
  ym2612_write(ym, 0, 0x27, 100);
  ym2612_write(ym, 1, 0x0A, 140);
  ok((ym2612_read_status(ym, 4128768) & 3) == 0x00,
     "timer B: no flag at 4096-sample boundary");
  ok((ym2612_read_status(ym, 4128769) & 3) == 0x02, "timer B: overflow at 4096 samples");

  ym2612_write(ym, 0, 0x26, 4200000);
  ym2612_write(ym, 1, 0xF0, 4200040);
  ym2612_write(ym, 0, 0x27, 4200200);
  ym2612_write(ym, 1, 0x08, 4200240);
  ym2612_write(ym, 0, 0x27, 4201000);
  ym2612_write(ym, 1, 0x0A, 4201040);
  ok((ym2612_read_status(ym, 4458385) & 3) == 0x02,
     "timer B: 256-sample reload overflow");
  free(ym);
}

static void test_busy(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);

  ym2612_reset(ym);
  ym2612_write(ym, 0, 0x48, 0);
  ym2612_write(ym, 1, 0x01, 40);
  ok(ym2612_busy_until(40) == 1386, "busy_until(40) is 1386 (timing_spec_2)");
  ok(ym2612_busy_until_samples(40) == 33264, "32-sample busy model is 33264");
  ok(ym2612_read_status(ym, 1385) == 0x80, "busy at 1385");
  ok(ym2612_read_status(ym, 1386) == 0x00, "not busy at 1386");
  free(ym);
}

static void test_instances(void)
{
  struct ym2612 *a = malloc(sizeof *a);
  struct ym2612 *b = malloc(sizeof *b);
  int16_t *ref = malloc(4096 * 2 * sizeof *ref);
  int16_t *mixed = malloc(4096 * 2 * sizeof *mixed);
  int16_t *scratch = malloc(4096 * 2 * sizeof *scratch);

  ym2612_reset(a);
  setup_four_op_patch(a, 0, 1082, 4, 3, 4, 0);
  render(a, 0, 4096, ref);

  ym2612_reset(a);
  ym2612_reset(b);
  setup_four_op_patch(a, 0, 1082, 4, 3, 4, 0);
  setup_four_op_patch(b, 0, 700, 2, 5, 6, 0);
  render(a, 0, 2048, mixed);
  render(b, 0, 2048, scratch);
  render(a, 2048 * YM2612_MCLK_PER_SAMPLE, 2048, mixed + 2 * 2048);

  ok(memcmp(ref, mixed, 4096 * 2 * sizeof *ref) == 0, "two instances do not interfere");
  free(scratch);
  free(mixed);
  free(ref);
  free(b);
  free(a);
}

static void test_lfo(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(16384 * 2 * sizeof *buf);
  uint64_t off_hash, on_hash;
  double min_rms = 1e30, max_rms = 0.0;
  size_t i;

  ym2612_reset(ym);
  op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 1, 0, 0, 0, 15, 0);
  freq_regs(ym, 0, 0, 1082, 4, 0);
  ctrl_regs(ym, 0, 0, 0, 7, 0xC0, 0);
  wr(ym, 0, 0xB4, 0xF0, 0);
  wr(ym, 0, 0x22, 0x0A, 0);
  wr(ym, 0, 0x28, 0x10, 0);
  render(ym, 0, 16384, buf);
  off_hash = hash_samples(buf, 16384);
  ok(peak(buf, 16384) > 100, "LFO amplitude modulation is non-silent");

  for (i = 0; i + 128 <= 16384; i += 128) {
    double sum = 0.0;
    size_t j;
    for (j = 0; j < 128; j++) {
      double v = buf[2 * (i + j)];
      sum += v * v;
    }
    sum = sqrt(sum / 128.0);
    if (sum < min_rms) min_rms = sum;
    if (sum > max_rms) max_rms = sum;
  }
  ok_close(max_rms / (min_rms > 0 ? min_rms : 1.0) > 2.0,
           "LFO AM at AMS 3 swings the envelope more than 2x", max_rms / min_rms, 4.0);

  ym2612_reset(ym);
  op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 0, 0, 0, 0, 15, 0);
  freq_regs(ym, 0, 0, 1082, 4, 0);
  ctrl_regs(ym, 0, 0, 7, 7, 0xC0, 0);
  wr(ym, 0, 0x22, 0x0A, 0);
  wr(ym, 0, 0x28, 0x10, 0);
  render(ym, 0, 16384, buf);
  on_hash = hash_samples(buf, 16384);
  ok(on_hash != off_hash, "LFO with PM and AM changes the output");

  free(buf);
  free(ym);
}

static void test_channel3_special(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(8192 * 2 * sizeof *buf);
  uint64_t normal, special;

  ym2612_reset(ym);
  setup_four_op_patch(ym, 2, 1082, 4, 7, 0, 0);
  render(ym, 0, 8192, buf);
  normal = hash_samples(buf, 8192);

  ym2612_reset(ym);
  setup_four_op_patch(ym, 2, 1082, 4, 7, 0, 0);
  wr(ym, 0, 0x27, 0x40, 0);
  wr(ym, 0, 0xAC, 0x22, 0);
  wr(ym, 0, 0xA8, 0x00, 0);
  wr(ym, 0, 0xAC, 0x23, 0);
  wr(ym, 0, 0xA9, 0x55, 0);
  wr(ym, 0, 0xAC, 0x24, 0);
  wr(ym, 0, 0xAA, 0x33, 0);
  render(ym, 0, 8192, buf);
  special = hash_samples(buf, 8192);
  ok(peak(buf, 8192) > 100 && special != normal,
     "channel 3 3-slot frequencies are audible and differ");

  free(buf);
  free(ym);
}

static void test_ssg(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(16384 * 2 * sizeof *buf);
  unsigned shape;
  int all_ok = 1;
  uint64_t first = 0;

  for (shape = 8; shape < 16; shape++) {
    uint64_t h;
    ym2612_reset(ym);
    op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 0, 31, 31, 15, 15, 0);
    wr(ym, 0, 0x90, (uint8_t)shape, 0);
    freq_regs(ym, 0, 0, 1082, 4, 0);
    ctrl_regs(ym, 0, 0, 0, 7, 0xC0, 0);
    wr(ym, 0, 0x28, 0x10, 0);
    render(ym, 0, 8192, buf);
    h = hash_samples(buf, 8192);
    if (shape == 8) first = h;
    if (shape != 8 && h == first) all_ok = 0;
  }
  ok(all_ok, "SSG-EG shapes 8..15 run and differ");

  ym2612_reset(ym);
  op_regs(ym, 0, 0, 0, 0, 1, 0, 0, 31, 0, 31, 31, 15, 15, 0);
  wr(ym, 0, 0x90, 0x09, 0);
  freq_regs(ym, 0, 0, 1082, 4, 0);
  ctrl_regs(ym, 0, 0, 0, 7, 0xC0, 0);
  wr(ym, 0, 0x28, 0x10, 0);
  render(ym, 0, 16384, buf);
  ok(buf[2 * 16000] == buf[2 * 16383] && buf[2 * 16383] == 0,
     "SSG-EG hold shape settles to silence");

  free(buf);
  free(ym);
}

static void test_csm(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(16384 * 2 * sizeof *buf);
  unsigned slot;

  ym2612_reset(ym);
  for (slot = 0; slot < 4; slot++) {
    op_regs(ym, 0, 2, slot, 0, 1, 0, 0, 31, 0, 16, 0, 15, 15, 0);
  }
  wr(ym, 0, 0xB2, 0x07, 0);
  wr(ym, 0, 0xB6, 0xC0, 0);
  freq_regs(ym, 0, 2, 1082, 4, 0);
  wr(ym, 0, 0x24, 63, 0);
  wr(ym, 0, 0x25, 0, 0);
  wr(ym, 0, 0x27, 0x85, 0);
  render(ym, 0, 16384, buf);
  ok(peak(buf, 16384) > 1000, "CSM mode retriggers channel 3 without a key-on write");
  free(buf);
  free(ym);
}

static void test_panning(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(8192 * 2 * sizeof *buf);
  int left_only, right_only, muted, right_zero = 1, left_zero = 1;
  size_t i;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 0, 0xB4, 0x80, 0);
  render(ym, 0, 8192, buf);
  left_only = peak(buf, 8192);
  for (i = 100; i < 8192; i++)
    if (buf[2 * i + 1] != 0) right_zero = 0;
  ok(right_zero && left_only > 1000, "panning: left only");

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 0, 0xB4, 0x40, 0);
  render(ym, 0, 8192, buf);
  right_only = peak(buf, 8192);
  for (i = 100; i < 8192; i++)
    if (buf[2 * i] != 0) left_zero = 0;
  ok(left_zero && right_only > 1000, "panning: right only");

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 0, 0xB4, 0x00, 0);
  render(ym, 0, 8192, buf);
  muted = peak(buf, 8192);
  ok(muted == 0, "panning: both sides muted is silence");
  free(buf);
  free(ym);
}

static void test_feedback(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(8192 * 2 * sizeof *buf);
  uint64_t no_fb, max_fb;

  ym2612_reset(ym);
  setup_four_op_patch(ym, 0, 1082, 4, 0, 0, 0);
  render(ym, 0, 8192, buf);
  no_fb = hash_samples(buf, 8192);
  ok(peak(buf, 8192) > 100, "feedback 0 is non-silent");

  ym2612_reset(ym);
  setup_four_op_patch(ym, 0, 1082, 4, 0, 7, 0);
  render(ym, 0, 8192, buf);
  max_fb = hash_samples(buf, 8192);
  ok(max_fb != no_fb && peak(buf, 8192) > 100, "feedback 7 changes and stays non-silent");
  free(buf);
  free(ym);
}

static void test_write_timing(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(64 * 2 * sizeof *buf);
  uint64_t now;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 50, buf);
  now = 50 * YM2612_MCLK_PER_SAMPLE;
  ym2612_write(ym, 0, 0xB4, now + 500);
  ym2612_write(ym, 1, 0x00, now + 520);
  render(ym, now, 3, buf);
  ok(buf[0] != 0 && buf[1] != 0, "write in the middle of a sample leaves that sample alone");
  ok(buf[2] == 0 && buf[3] == 0 && buf[4] == 0 && buf[5] == 0,
     "write takes effect at the next sample boundary");
  free(buf);
  free(ym);
}

static void test_write_bursts(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  struct ym2612 *ref = malloc(sizeof *ref);
  int16_t *a = malloc(2048 * 2 * sizeof *a);
  int16_t *b = malloc(2048 * 2 * sizeof *b);
  unsigned i;

  /* YM-D11: 400 data writes inside one sample period all reach the register
     in the order given; the last write wins. */
  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  ym2612_write(ym, 0, 0x40, 1000);
  for (i = 0; i < 400; i++)
    ym2612_write(ym, 1, (uint8_t)(i == 399 ? 127 : (i & 0x3F)), 500 + i);
  ok(ym->op[0][0].tl == 127, "400 same-sample writes keep the last value");

  ym2612_reset(ref);
  setup_alg7_note(ref, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  ym2612_write(ref, 0, 0x40, 1000);
  ym2612_write(ref, 1, 127, 0);
  render(ym, 0, 2048, a);
  render(ref, 0, 2048, b);
  ok(memcmp(a, b, 2048 * 2 * sizeof *a) == 0,
     "400 same-sample writes sound like one boundary write");

  /* 5000 writes spread over one frame (889 samples), about six per sample.
     Each sample must see the last write that maps to it; a chip that only
     gets that final write at the boundary must render identically. */
  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  ym2612_write(ym, 0, 0x40, 0);
  for (i = 0; i < 5000; i++)
    ym2612_write(ym, 1, (uint8_t)((i / 6) * 7 & 0x7F), (uint64_t)(i / 6) * 1008 + 1 + (i % 6) * 150);

  ym2612_reset(ref);
  setup_alg7_note(ref, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  ym2612_write(ref, 0, 0x40, 0);
  for (i = 0; i < 834; i++)
    ym2612_write(ref, 1, (uint8_t)(i * 7 & 0x7F), (uint64_t)(i + 1) * 1008);
  render(ym, 0, 1024, a);
  render(ref, 0, 1024, b);
  ok(memcmp(a, b, 1024 * 2 * sizeof *a) == 0,
     "5000 writes in one frame keep their per-sample order");

  /* A write exactly on a sample boundary affects that sample; one clock
     before it affects the same sample. */
  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 20, a);
  ym2612_write(ym, 0, 0xB4, 20 * YM2612_MCLK_PER_SAMPLE);
  ym2612_write(ym, 1, 0x00, 20 * YM2612_MCLK_PER_SAMPLE);
  render(ym, 20 * YM2612_MCLK_PER_SAMPLE, 4, a);
  ok(a[0] == 0 && a[1] == 0, "write on a sample boundary affects that sample");

  ym2612_reset(ref);
  setup_alg7_note(ref, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ref, 0, 20, b);
  ym2612_write(ref, 0, 0xB4, 20 * YM2612_MCLK_PER_SAMPLE - 1);
  ym2612_write(ref, 1, 0x00, 20 * YM2612_MCLK_PER_SAMPLE - 1);
  render(ref, 20 * YM2612_MCLK_PER_SAMPLE, 4, b);
  ok(b[0] == 0 && b[1] == 0, "write one clock before a boundary affects the same sample");

  /* Time going backwards by less than one sample: the write maps to the
     sample the synthesis position is already waiting on, so it applies to
     the next sample and never rewrites an already-synthesised one. */
  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  render(ym, 0, 20, a);
  ym2612_write(ym, 0, 0xB4, 20 * YM2612_MCLK_PER_SAMPLE - 1);
  ym2612_write(ym, 1, 0x80, 20 * YM2612_MCLK_PER_SAMPLE - 1);
  ym2612_write(ym, 0, 0xB4, 20 * YM2612_MCLK_PER_SAMPLE - 8);
  ym2612_write(ym, 1, 0x00, 20 * YM2612_MCLK_PER_SAMPLE - 8);
  render(ym, 20 * YM2612_MCLK_PER_SAMPLE, 4, a + 2 * 20);
  ok(a[2 * 19] != 0 && a[2 * 19 + 1] != 0,
     "backwards write leaves the earlier sample alone");
  ok(a[2 * 20] == 0 && a[2 * 20 + 1] == 0,
     "backwards write applies to the next sample");

  free(b);
  free(a);
  free(ref);
  free(ym);
}

static void test_address_latch(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);

  ym2612_reset(ym);
  ym2612_write(ym, 0, 0x40, 0);
  ym2612_write(ym, 2, 0x41, 10);
  ym2612_write(ym, 1, 0x55, 20);
  ok(ym->op[0][0].tl == 0 && ym->op[4][0].tl == 0x55 && ym->op[1][0].tl == 0,
     "data port 1 writes the part and register of the last address write");

  ym2612_reset(ym);
  ym2612_write(ym, 2, 0x41, 0);
  ym2612_write(ym, 0, 0x40, 10);
  ym2612_write(ym, 3, 0x66, 20);
  ok(ym->op[0][0].tl == 0x66 && ym->op[4][0].tl == 0,
     "data port 3 after an address on port 0 writes part 0");

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 2, 0x28, 0x00, 100);
  wr(ym, 2, 0x2B, 0x80, 200);
  wr(ym, 2, 0x27, 0x05, 300);
  wr(ym, 2, 0x22, 0x08, 400);
  ok(ym->op[0][0].keyed && !ym->dac_enable && ym->timer_mode == 0 && !ym->lfo_enable,
     "registers 0x20-0x2F written through part 1 are ignored");
  free(ym);
}

static void test_pending_ring(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  struct ym2612 *ref = malloc(sizeof *ref);
  int16_t *a = malloc(64 * 2 * sizeof *a);
  int16_t *b = malloc(64 * 2 * sizeof *b);
  uint64_t far = (uint64_t)(YM2612_PENDING_SAMPLES + 100) * YM2612_MCLK_PER_SAMPLE;

  ym2612_reset(ym);
  setup_alg7_note(ym, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  wr(ym, 0, 0x40, 127, far);
  ok(ym->dropped_samples == 101 && ym->next_sample == YM2612_PENDING_SAMPLES + 101,
     "an undrained ring drops the oldest samples and counts them");

  ym2612_reset(ref);
  setup_alg7_note(ref, 1082, 4, 1, 0, 31, 0, 0, 0, 15, 0);
  ym2612_run_until(ref, 101 * YM2612_MCLK_PER_SAMPLE, NULL, 101);
  ym2612_run_until(ref, 165 * YM2612_MCLK_PER_SAMPLE, b, 64);
  ok(ym2612_run_until(ym, far, a, 64) == 64 && peak(b, 64) > 100 &&
     memcmp(a, b, 64 * 2 * sizeof *a) == 0,
     "after a drop the ring hands out the newest samples, starting at sample 101");
  {
    size_t n, total = 0;
    while ((n = ym2612_run_until(ym, far, a, 64)) != 0) total += n;
    ok(total == 8292 - 165 && ym->pending_count == 1,
       "the ring hands out every kept sample before the target exactly once");
  }

  ym2612_reset(ym);
  ym2612_read_status(ym, 100 * YM2612_MCLK_PER_SAMPLE);
  ok(ym->next_sample == 100 && ym->pending_count == 100,
     "a status read synthesises up to its time");
  free(b);
  free(a);
  free(ref);
  free(ym);
}

static void test_determinism(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *a = malloc(8192 * 2 * sizeof *a);
  int16_t *b = malloc(8192 * 2 * sizeof *b);

  ym2612_reset(ym);
  setup_four_op_patch(ym, 0, 1082, 4, 5, 6, 0);
  render(ym, 0, 8192, a);
  ym2612_reset(ym);
  setup_four_op_patch(ym, 0, 1082, 4, 5, 6, 0);
  render(ym, 0, 8192, b);
  ok(memcmp(a, b, 8192 * 2 * sizeof *a) == 0, "determinism across two runs");
  free(b);
  free(a);
  free(ym);
}

static void run_all(void)
{
  test_silence();
  test_frequency();
  test_harmonics();
  test_multiple();
  test_total_level();
  test_envelope();
  test_key_off_silence();
  test_algorithms();
  test_dac();
  test_timers();
  test_busy();
  test_instances();
  test_lfo();
  test_channel3_special();
  test_ssg();
  test_csm();
  test_panning();
  test_feedback();
  test_write_timing();
  test_write_bursts();
  test_address_latch();
  test_pending_ring();
  test_determinism();
}

static int run_perf(void)
{
  struct ym2612 *ym = malloc(sizeof *ym);
  int16_t *buf = malloc(1024 * 2 * sizeof *buf);
  unsigned channels = 6;
  uint64_t now = 0;
  size_t samples = 0;
  size_t want = 5 * YM2612_SAMPLE_RATE;
  clock_t start, end;
  double audio, cpu;

  ym2612_reset(ym);
  for (unsigned c = 0; c < channels; c++) {
    unsigned part = c / 3, channel = c % 3;
    unsigned slot;
    for (slot = 0; slot < 4; slot++)
      op_regs(ym, part, channel, slot, c & 7, 1 + (slot & 1), (unsigned)(slot * 8), 1, 31,
              1, 10, 5, 4, 8, now);
    freq_regs(ym, part, channel, (unsigned)(400 + c * 111), 3 + (c & 3), now);
    ctrl_regs(ym, part, channel, 7, c & 7, 0xC0 | ((c & 1) ? 0x80 : 0x40), now);
  }
  wr(ym, 0, 0x22, 0x0F, now);
  wr(ym, 0, 0x28, 0xF0, now);
  wr(ym, 2, 0x28, 0xF0, now);

  start = clock();
  while (samples < want) {
    size_t n = render(ym, now, 1024, buf);
    now += n * YM2612_MCLK_PER_SAMPLE;
    samples += n;
  }
  end = clock();

  audio = (double)samples / SAMPLE_RATE;
  cpu = (double)(end - start) / CLOCKS_PER_SEC;
  printf("perf: %.2f s audio in %.3f s cpu = %.1f x realtime (6 channels, -O2)\n", audio,
         cpu, audio / cpu);
  free(buf);
  free(ym);
  return cpu > 0.0 ? 0 : 1;
}

int main(int argc, char **argv)
{
  if (argc > 1 && strcmp(argv[1], "--perf") == 0) return run_perf();
  run_all();
  if (g_fail != 0) {
    printf("FAIL: check-ym cases=%d failed=%d\n", g_case, g_fail);
    return 1;
  }
  printf("PASS: check-ym cases=%d\n", g_case);
  return 0;
}
