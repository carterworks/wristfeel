/* Compares the native game's sound write log and WAV with a reference capture
   (docs/notes/ref_sound_capture.md 2 for the log format, sound_wiring.md 7 for
   the thresholds).  Prints one "movie" line and "FAIL ..." lines; exits 1 on
   any failure. */
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define FRAME_MCLK 896040
#define OUTPUT_RATE 48000
#define LAG 64
#define DAC_BAND 256

/* sound_wiring.md 7.2 has the measurements behind every limit.  The game's
   68000 is not cycle-exact against the reference, so its mailbox polls race
   the Z80 differently and writes move inside a frame (largest offset measured
   on level1, idle and sound_test: 82,380 mclk); the vertical interrupt pulls
   both back together every frame, so an eighth of a frame bounds it while a
   lost or repeated command, which slips by whole frames, still fails. */
#define WRITE_TIME_TOLERANCE (FRAME_MCLK / 8)
/* Measured without defects: DAC count drift at most 38 writes, at most 4.4 %
   of DAC bytes unmatched (sample starts one DAC period apart), correlation at
   least 0.889, level within 0.24 dB, envelope at least 0.998.  With the FM
   busy bit disabled: drift 132, 15 % unmatched, correlation 0.788. */
#define DAC_DRIFT_LIMIT 80
#define DAC_UNMATCHED_LIMIT 0.08
#define CORRELATION_LIMIT 0.85
#define LEVEL_LIMIT_DB 0.5
#define ENVELOPE_LIMIT 0.99

enum { CLASS_M68K, CLASS_Z80_FM, CLASS_DAC, CLASS_COUNT };
static const char *const class_names[CLASS_COUNT] = { "68000", "Z80 FM", "Z80 DAC" };

struct write {
  int64_t time;
  uint8_t is_psg, port, value;
};

struct write_list {
  struct write *items;
  size_t count, capacity;
};

struct sound_log {
  struct write_list cls[CLASS_COUNT];
};

static int failures;

#define FAIL(...) do { printf("FAIL: " __VA_ARGS__); printf("\n"); failures++; } while (0)

static void push(struct write_list *l, struct write w)
{
  if (l->count == l->capacity) {
    l->capacity = l->capacity ? 2 * l->capacity : 4096;
    l->items = realloc(l->items, l->capacity * sizeof *l->items);
    if (!l->items) {
      printf("FAIL: out of memory\n");
      exit(1);
    }
  }
  l->items[l->count++] = w;
}

/* The DAC is YM part 0 register 0x2A; both processors share the address
   latch, so it is tracked over the merged, time-ordered log. */
static int read_log(const char *path, int64_t end, struct sound_log *log)
{
  FILE *f = fopen(path, "r");
  char line[256];
  unsigned latch[2] = { 0x100, 0x100 };

  if (!f) return 0;
  memset(log, 0, sizeof *log);
  while (fgets(line, sizeof line, f)) {
    long long time;
    unsigned port, value;
    char who[8];
    struct write w = { 0 };
    int z80, is_dac;

    if (sscanf(line, "%lld ym %u %x %7s", &time, &port, &value, who) == 4) {
      if (port > 3) continue;
      w.port = (uint8_t)port;
    } else if (sscanf(line, "%lld psg %x %7s", &time, &value, who) == 3) {
      w.is_psg = 1;
    } else {
      continue;
    }
    if (time >= end) break;
    w.time = time;
    w.value = (uint8_t)value;
    z80 = strcmp(who, "z80") == 0;
    is_dac = 0;
    if (!w.is_psg) {
      unsigned part = w.port >> 1;
      if (!(w.port & 1)) latch[part] = w.value;
      is_dac = part == 0 && (w.port == 0 ? w.value == 0x2A : latch[0] == 0x2A);
    }
    if (!z80) push(&log->cls[CLASS_M68K], w);
    else push(&log->cls[is_dac ? CLASS_DAC : CLASS_Z80_FM], w);
  }
  fclose(f);
  return 1;
}

struct exact_result {
  size_t compared, differing, late;
  int64_t worst_time;
};

/* 68000 and Z80 FM writes: the same sequence of (chip, port, value), each
   within WRITE_TIME_TOLERANCE of its reference time. */
static struct exact_result compare_exact(const char *movie, int cls, const struct write_list *ref,
                                         const struct write_list *ours)
{
  struct exact_result r = { 0 };
  size_t n = ref->count < ours->count ? ref->count : ours->count;

  for (size_t i = 0; i < n; i++) {
    const struct write *a = &ref->items[i], *b = &ours->items[i];
    int64_t dt = b->time - a->time;
    r.compared++;
    if (a->is_psg != b->is_psg || a->port != b->port || a->value != b->value) {
      if (r.differing == 0)
        FAIL("%s %s write %zu at %" PRId64 ": ours %s %u %02X, reference %s %u %02X", movie,
             class_names[cls], i, a->time, b->is_psg ? "psg" : "ym", b->port, b->value,
             a->is_psg ? "psg" : "ym", a->port, a->value);
      r.differing++;
      continue;
    }
    if (llabs(dt) > llabs(r.worst_time)) r.worst_time = dt;
    if (llabs(dt) > WRITE_TIME_TOLERANCE) {
      if (r.late == 0)
        FAIL("%s %s write %zu at %" PRId64 " is %" PRId64 " mclk from the reference's", movie,
             class_names[cls], i, a->time, dt);
      r.late++;
    }
  }
  if (ref->count != ours->count) {
    FAIL("%s %s writes: ours %zu, reference %zu", movie, class_names[cls], ours->count,
         ref->count);
    r.differing += ref->count > ours->count ? ref->count - n : ours->count - n;
  }
  return r;
}

/* Longest common subsequence of the DAC data bytes inside a diagonal band:
   the two streams differ only by a few bytes where a sample starts or stops
   one DAC period apart, so the band never needs to be wide. */
static size_t banded_lcs(const uint8_t *a, size_t na, const uint8_t *b, size_t nb)
{
  const long width = 2 * DAC_BAND + 1;
  uint32_t *prev = calloc((size_t)width, sizeof *prev), *cur = calloc((size_t)width, sizeof *cur);
  size_t best = 0;

  if (!prev || !cur) {
    printf("FAIL: out of memory\n");
    exit(1);
  }
  /* cell k of row i is column j = i + k - DAC_BAND */
  for (size_t i = 1; i <= na; i++) {
    for (long k = 0; k < width; k++) {
      long j = (long)i + k - DAC_BAND;
      uint32_t v = 0;
      if (j >= 1 && (size_t)j <= nb) {
        uint32_t up = k + 1 < width ? prev[k + 1] : 0;
        uint32_t left = k > 0 ? cur[k - 1] : 0;
        uint32_t diag = prev[k];
        v = up > left ? up : left;
        if (a[i - 1] == b[j - 1] && diag + 1 > v) v = diag + 1;
      }
      cur[k] = v;
    }
    uint32_t *t = prev;
    prev = cur;
    cur = t;
  }
  for (long k = 0; k < width; k++) {
    long j = (long)na + k - DAC_BAND;
    if (j >= 0 && (size_t)j <= nb && prev[k] > best) best = prev[k];
  }
  free(prev);
  free(cur);
  return best;
}

struct dac_result {
  size_t ref_bytes, our_bytes, unmatched;
  long max_drift;
};

static struct dac_result compare_dac(const char *movie, const struct write_list *ref,
                                     const struct write_list *ours, unsigned frames)
{
  struct dac_result r = { 0 };
  uint8_t *a = malloc(ref->count + 1), *b = malloc(ours->count + 1);
  size_t ia = 0, ib = 0, lcs;
  long cum = 0;

  if (!a || !b) {
    printf("FAIL: out of memory\n");
    exit(1);
  }
  for (unsigned f = 1; f <= frames; f++) {
    int64_t end = (int64_t)f * FRAME_MCLK;
    while (ia < ref->count && ref->items[ia].time < end) { cum--; ia++; }
    while (ib < ours->count && ours->items[ib].time < end) { cum++; ib++; }
    if (labs(cum) > r.max_drift) r.max_drift = labs(cum);
  }
  for (size_t i = 0; i < ref->count; i++)
    if (ref->items[i].port == 1) a[r.ref_bytes++] = ref->items[i].value;
  for (size_t i = 0; i < ours->count; i++)
    if (ours->items[i].port == 1) b[r.our_bytes++] = ours->items[i].value;
  lcs = banded_lcs(a, r.ref_bytes, b, r.our_bytes);
  r.unmatched = (r.ref_bytes - lcs) + (r.our_bytes - lcs);
  if (r.max_drift > DAC_DRIFT_LIMIT)
    FAIL("%s DAC write counts drift apart by %ld writes at a frame end (limit %d)", movie,
         r.max_drift, DAC_DRIFT_LIMIT);
  if ((double)r.unmatched > DAC_UNMATCHED_LIMIT * (double)(r.ref_bytes ? r.ref_bytes : 1))
    FAIL("%s %zu of %zu DAC bytes have no partner in the reference stream (limit %.2f %%)",
         movie, r.unmatched, r.ref_bytes, 100 * DAC_UNMATCHED_LIMIT);
  free(a);
  free(b);
  return r;
}

struct wav {
  FILE *f;
  unsigned channels;
  uint64_t frames;
};

static int wav_open_read(const char *path, struct wav *w)
{
  uint8_t header[12], chunk[8];

  memset(w, 0, sizeof *w);
  if (!(w->f = fopen(path, "rb"))) return 0;
  if (fread(header, 1, 12, w->f) != 12 || memcmp(header, "RIFF", 4) ||
      memcmp(header + 8, "WAVE", 4))
    goto fail;
  while (fread(chunk, 1, 8, w->f) == 8) {
    uint32_t size = chunk[4] | (chunk[5] << 8) | (chunk[6] << 16) | ((uint32_t)chunk[7] << 24);
    if (!memcmp(chunk, "fmt ", 4)) {
      uint8_t fmt[16];
      if (size < 16 || fread(fmt, 1, 16, w->f) != 16) goto fail;
      w->channels = fmt[2] | (fmt[3] << 8);
      if ((fmt[4] | (fmt[5] << 8) | (fmt[6] << 16)) != OUTPUT_RATE || fmt[14] != 16 ||
          w->channels < 1 || w->channels > 2)
        goto fail;
      fseek(w->f, (long)(size - 16 + (size & 1)), SEEK_CUR);
    } else if (!memcmp(chunk, "data", 4) && w->channels) {
      w->frames = size / (2u * w->channels);
      return 1;
    } else {
      fseek(w->f, (long)(size + (size & 1)), SEEK_CUR);
    }
  }
fail:
  fclose(w->f);
  w->f = NULL;
  return 0;
}

static int16_t *wav_read_left(struct wav *w, uint64_t frames)
{
  int16_t *out = malloc(frames * sizeof *out), pair[2];

  if (!out) {
    printf("FAIL: out of memory\n");
    exit(1);
  }
  for (uint64_t i = 0; i < frames; i++) {
    if (fread(pair, 2, w->channels, w->f) != w->channels) {
      free(out);
      return NULL;
    }
    out[i] = pair[0];
  }
  return out;
}

struct audio_result {
  double correlation, level_db, envelope;
  int lag;
  uint64_t frames;
};

/* The same three measures as ./dev check-sound: best correlation over lags of
   +-64 output samples, the level ratio at that lag, and the correlation of
   per-second RMS. */
static struct audio_result compare_audio(const char *movie, const char *ref_path,
                                         const char *our_path, uint64_t expect_frames)
{
  struct audio_result r = { 0 };
  struct wav ref, ours;
  int16_t *x, *y;
  double xx = 0, xy[2 * LAG + 1] = { 0 }, yy[2 * LAG + 1] = { 0 };
  double ma = 0, mb = 0, sab = 0, saa = 0, sbb = 0;
  size_t seconds;
  double *env_a, *env_b;

  if (!wav_open_read(ref_path, &ref)) {
    FAIL("%s cannot read reference WAV %s", movie, ref_path);
    return r;
  }
  if (!wav_open_read(our_path, &ours)) {
    FAIL("%s cannot read WAV %s", movie, our_path);
    fclose(ref.f);
    return r;
  }
  if (ours.frames != expect_frames)
    FAIL("%s WAV has %" PRIu64 " frames, expected %" PRIu64, movie, ours.frames, expect_frames);
  r.frames = ref.frames < ours.frames ? ref.frames : ours.frames;
  x = wav_read_left(&ref, r.frames);
  y = wav_read_left(&ours, r.frames);
  fclose(ref.f);
  fclose(ours.f);
  if (!x || !y) {
    FAIL("%s short WAV data", movie);
    free(x);
    free(y);
    return r;
  }
  for (uint64_t i = LAG; i + LAG < r.frames; i++) {
    double a = x[i];
    xx += a * a;
    for (int lag = -LAG; lag <= LAG; lag++) {
      double b = y[i - lag];
      xy[lag + LAG] += a * b;
      yy[lag + LAG] += b * b;
    }
  }
  r.correlation = -2;
  for (int lag = -LAG; lag <= LAG; lag++) {
    if (xx <= 0 || yy[lag + LAG] <= 0) continue;
    double c = xy[lag + LAG] / sqrt(xx * yy[lag + LAG]);
    if (c > r.correlation) {
      r.correlation = c;
      r.lag = lag;
      r.level_db = 20 * log10(sqrt(yy[lag + LAG] / xx));
    }
  }
  seconds = (size_t)(r.frames / OUTPUT_RATE);
  env_a = calloc(seconds + 1, sizeof *env_a);
  env_b = calloc(seconds + 1, sizeof *env_b);
  for (size_t s = 0; s < seconds; s++) {
    double ea = 0, eb = 0;
    for (size_t i = s * OUTPUT_RATE; i < (s + 1) * OUTPUT_RATE; i++) {
      ea += (double)x[i] * x[i];
      eb += (double)y[i] * y[i];
    }
    env_a[s] = sqrt(ea / OUTPUT_RATE);
    env_b[s] = sqrt(eb / OUTPUT_RATE);
    ma += env_a[s];
    mb += env_b[s];
  }
  if (seconds) {
    ma /= (double)seconds;
    mb /= (double)seconds;
  }
  for (size_t s = 0; s < seconds; s++) {
    sab += (env_a[s] - ma) * (env_b[s] - mb);
    saa += (env_a[s] - ma) * (env_a[s] - ma);
    sbb += (env_b[s] - mb) * (env_b[s] - mb);
  }
  r.envelope = saa > 0 && sbb > 0 ? sab / sqrt(saa * sbb) : 0;
  if (r.correlation < CORRELATION_LIMIT)
    FAIL("%s audio correlation %.4f (limit %.2f)", movie, r.correlation, CORRELATION_LIMIT);
  if (fabs(r.level_db) > LEVEL_LIMIT_DB)
    FAIL("%s audio level %+.2f dB from the reference (limit %.1f)", movie, r.level_db,
         LEVEL_LIMIT_DB);
  if (r.envelope < ENVELOPE_LIMIT)
    FAIL("%s per-second RMS correlation %.4f (limit %.2f)", movie, r.envelope, ENVELOPE_LIMIT);
  free(env_a);
  free(env_b);
  free(x);
  free(y);
  return r;
}

static uint64_t expected_output_frames(unsigned frames)
{
  return (uint64_t)(((__int128)frames * FRAME_MCLK * OUTPUT_RATE + 53693175 - 1) / 53693175);
}

int main(int argc, char **argv)
{
  const char *movie = NULL, *ref_log = NULL, *log = NULL, *ref_wav = NULL, *wav = NULL;
  unsigned frames = 0;
  struct sound_log ref, ours;
  struct exact_result exact[2];
  struct dac_result dac;
  struct audio_result audio;
  size_t writes = 0, differing = 0;

  for (int i = 1; i + 1 < argc; i += 2) {
    if (!strcmp(argv[i], "--movie")) movie = argv[i + 1];
    else if (!strcmp(argv[i], "--ref-log")) ref_log = argv[i + 1];
    else if (!strcmp(argv[i], "--log")) log = argv[i + 1];
    else if (!strcmp(argv[i], "--ref-wav")) ref_wav = argv[i + 1];
    else if (!strcmp(argv[i], "--wav")) wav = argv[i + 1];
    else if (!strcmp(argv[i], "--frames")) frames = (unsigned)strtoul(argv[i + 1], NULL, 0);
  }
  if (!movie || !ref_log || !log || !ref_wav || !wav || !frames) {
    printf("FAIL: usage: compare_sound --movie M --frames N --ref-log F --log F "
           "--ref-wav F --wav F\n");
    return 1;
  }
  if (!read_log(ref_log, (int64_t)frames * FRAME_MCLK, &ref)) {
    printf("FAIL: %s cannot read %s\n", movie, ref_log);
    return 1;
  }
  if (!read_log(log, (int64_t)frames * FRAME_MCLK, &ours)) {
    printf("FAIL: %s cannot read %s\n", movie, log);
    return 1;
  }
  for (int c = 0; c < 2; c++) {
    exact[c] = compare_exact(movie, c, &ref.cls[c], &ours.cls[c]);
    writes += exact[c].compared;
    differing += exact[c].differing + exact[c].late;
  }
  dac = compare_dac(movie, &ref.cls[CLASS_DAC], &ours.cls[CLASS_DAC], frames);
  writes += ours.cls[CLASS_DAC].count;
  audio = compare_audio(movie, ref_wav, wav, expected_output_frames(frames));

  printf("movie %s frames=%u 68000 writes=%zu (differing %zu, beyond %d mclk %zu, worst %+" PRId64
         ") Z80 FM writes=%zu (differing %zu, beyond %zu, worst %+" PRId64 ") DAC bytes ours=%zu"
         " reference=%zu unmatched=%zu max_drift=%ld audio frames=%" PRIu64
         " correlation=%.4f lag=%d level=%+.2fdB envelope=%.4f writes=%zu differing=%zu\n",
         movie, frames, exact[0].compared, exact[0].differing, WRITE_TIME_TOLERANCE, exact[0].late,
         exact[0].worst_time, exact[1].compared, exact[1].differing, exact[1].late,
         exact[1].worst_time, dac.our_bytes, dac.ref_bytes, dac.unmatched, dac.max_drift,
         audio.frames, audio.correlation, audio.lag, audio.level_db, audio.envelope, writes,
         differing);
  for (int c = 0; c < CLASS_COUNT; c++) {
    free(ref.cls[c].items);
    free(ours.cls[c].items);
  }
  return failures ? 1 : 0;
}
