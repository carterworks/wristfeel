/*
 * Register-write log to audio oracle for the YM2612 / SN76489 pair.
 * Built against the reference emulator's own FM and PSG cores, compiled in
 * place from $GPGX_SRC. Test tool only: never linked into the game.
 */
#define _POSIX_C_SOURCE 200809L

#include <errno.h>
#include <getopt.h>
#include <math.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define MAX_INPUTS 8
#include "config.h"
#include "system.h"
#include "ym2612.h"
#include "psg.h"
#include "blip_buf.h"

t_config config;
t_snd snd;
int8 audio_hard_disable;

#define SAMPLE_MCLK        1008
#define MCLOCK_NTSC        53693175
#define OUTPUT_RATE        53267
#define CHUNK_SAMPLES      1000
#define STATUS_LINE_MAX    64

enum event_kind { EV_YM, EV_PSG, EV_STATUS };

struct event {
  int64_t time;
  enum event_kind kind;
  int port;
  int value;
};

struct options {
  int chip_type;
  int psg_preamp;
  int channels;
};

struct result {
  int16_t *samples;
  size_t count;
  uint64_t hash;
  char *status;
  size_t status_len;
};

struct line_buffer {
  char *data;
  size_t len;
  size_t cap;
};

static int line_buffer_add(struct line_buffer *b, const char *format, ...)
{
  va_list ap;
  va_start(ap, format);
  int need = vsnprintf(NULL, 0, format, ap);
  va_end(ap);
  if (need < 0) return -1;
  if (b->len + (size_t)need + 1 > b->cap) {
    size_t cap = b->cap ? b->cap : 4096;
    while (cap < b->len + (size_t)need + 1) cap *= 2;
    char *p = realloc(b->data, cap);
    if (!p) return -1;
    b->data = p;
    b->cap = cap;
  }
  va_start(ap, format);
  vsnprintf(b->data + b->len, (size_t)need + 1, format, ap);
  va_end(ap);
  b->len += (size_t)need;
  return 0;
}

static int parse_int64(const char *s, int64_t *out)
{
  char *end = NULL;
  errno = 0;
  long long v = strtoll(s, &end, 0);
  if (errno || !end || *end) return -1;
  *out = (int64_t)v;
  return 0;
}

static int parse_long(const char *s, long *out)
{
  char *end = NULL;
  errno = 0;
  long v = strtol(s, &end, 0);
  if (errno || !end || *end) return -1;
  *out = v;
  return 0;
}

static int parse_log(const char *text, struct event **events_out, size_t *count_out,
                     int64_t *end_out, char *err, size_t errlen)
{
  struct event *events = NULL;
  size_t count = 0, cap = 0;
  int64_t end_time = -1;
  int seen_end = 0;
  int64_t last_time = 0;
  const char *p = text;
  int line_no = 0;

  while (*p) {
    const char *line_end = strchr(p, '\n');
    size_t len = line_end ? (size_t)(line_end - p) : strlen(p);
    char line[512];
    if (len >= sizeof(line)) {
      snprintf(err, errlen, "line %d is too long", line_no + 1);
      free(events);
      return -1;
    }
    memcpy(line, p, len);
    line[len] = 0;
    if (line_end) p = line_end + 1; else p += len;
    line_no++;

    char *q = line;
    while (*q == ' ' || *q == '\t') q++;
    size_t qlen = strlen(q);
    while (qlen && (q[qlen - 1] == ' ' || q[qlen - 1] == '\t' || q[qlen - 1] == '\r')) q[--qlen] = 0;
    if (!qlen || q[0] == '#' || q[0] == ';') continue;

    char *save = NULL;
    char *tok = strtok_r(q, " \t", &save);
    if (!tok) continue;

    if (!strcmp(tok, "end")) {
      if (seen_end) { snprintf(err, errlen, "line %d: duplicate end", line_no); free(events); return -1; }
      char *time_tok = strtok_r(NULL, " \t", &save);
      if (!time_tok || strtok_r(NULL, " \t", &save)) {
        snprintf(err, errlen, "line %d: end needs exactly one time", line_no);
        free(events); return -1;
      }
      if (parse_int64(time_tok, &end_time) || end_time < 0) {
        snprintf(err, errlen, "line %d: bad end time '%s'", line_no, time_tok);
        free(events); return -1;
      }
      if (end_time < last_time) {
        snprintf(err, errlen, "line %d: end time is before the last event", line_no);
        free(events); return -1;
      }
      seen_end = 1;
      continue;
    }

    int64_t time;
    if (parse_int64(tok, &time) || time < 0) {
      snprintf(err, errlen, "line %d: bad time '%s'", line_no, tok);
      free(events); return -1;
    }
    if (seen_end) {
      snprintf(err, errlen, "line %d: event after end", line_no);
      free(events); return -1;
    }
    if (time < last_time) {
      snprintf(err, errlen, "line %d: time goes backwards", line_no);
      free(events); return -1;
    }
    last_time = time;

    char *kind = strtok_r(NULL, " \t", &save);
    struct event ev = { .time = time, .kind = EV_YM, .port = 0, .value = 0 };
    if (!kind) { snprintf(err, errlen, "line %d: missing event", line_no); free(events); return -1; }

    if (!strcmp(kind, "ym")) {
      char *port_tok = strtok_r(NULL, " \t", &save);
      char *value_tok = strtok_r(NULL, " \t", &save);
      long port, value;
      if (!port_tok || !value_tok || strtok_r(NULL, " \t", &save)) {
        snprintf(err, errlen, "line %d: ym needs <port> <value>", line_no);
        free(events); return -1;
      }
      if (parse_long(port_tok, &port) || port < 0 || port > 3) {
        snprintf(err, errlen, "line %d: bad ym port '%s'", line_no, port_tok);
        free(events); return -1;
      }
      if (parse_long(value_tok, &value) || value < 0 || value > 255) {
        snprintf(err, errlen, "line %d: bad ym value '%s'", line_no, value_tok);
        free(events); return -1;
      }
      ev.kind = EV_YM;
      ev.port = (int)port;
      ev.value = (int)value;
    } else if (!strcmp(kind, "psg")) {
      char *value_tok = strtok_r(NULL, " \t", &save);
      long value;
      if (!value_tok || strtok_r(NULL, " \t", &save)) {
        snprintf(err, errlen, "line %d: psg needs one value", line_no);
        free(events); return -1;
      }
      if (parse_long(value_tok, &value) || value < 0 || value > 255) {
        snprintf(err, errlen, "line %d: bad psg value '%s'", line_no, value_tok);
        free(events); return -1;
      }
      ev.kind = EV_PSG;
      ev.value = (int)value;
    } else if (!strcmp(kind, "status")) {
      if (strtok_r(NULL, " \t", &save)) {
        snprintf(err, errlen, "line %d: status takes no value", line_no);
        free(events); return -1;
      }
      ev.kind = EV_STATUS;
    } else {
      snprintf(err, errlen, "line %d: unknown event '%s'", line_no, kind);
      free(events); return -1;
    }

    if (count == cap) {
      size_t next = cap ? cap * 2 : 64;
      struct event *ep = realloc(events, next * sizeof(*events));
      if (!ep) { snprintf(err, errlen, "out of memory"); free(events); return -1; }
      events = ep;
      cap = next;
    }
    events[count++] = ev;
  }

  if (!seen_end) {
    snprintf(err, errlen, "missing end event");
    free(events);
    return -1;
  }
  *events_out = events;
  *count_out = count;
  *end_out = end_time;
  return 0;
}

static int16_t clamp16(int32_t v)
{
  if (v > 32767) return 32767;
  if (v < -32768) return -32768;
  return (int16_t)v;
}

struct renderer {
  int16_t *out;
  size_t out_count;
  size_t written;
  int32_t chunk[CHUNK_SAMPLES * 2];
  int have;
  int16_t psgbuf[CHUNK_SAMPLES * 2];
  blip_t *blip;
  int64_t psg_base;
  int64_t busy_until;
  struct line_buffer status;
};

static int flush_chunk(struct renderer *r, char *err, size_t errlen)
{
  if (r->have <= 0) return 0;
  unsigned duration = (unsigned)(r->have * SAMPLE_MCLK);
  psg_end_frame(duration);
  blip_end_frame(r->blip, duration);
  int got = blip_read_samples(r->blip, r->psgbuf, r->have);
  if (got != r->have) {
    snprintf(err, errlen, "PSG produced %d samples, expected %d", got, r->have);
    return -1;
  }
  for (int k = 0; k < r->have; k++) {
    r->out[(r->written + (size_t)k) * 2 + 0] = clamp16(r->chunk[k * 2 + 0] + r->psgbuf[k * 2 + 0]);
    r->out[(r->written + (size_t)k) * 2 + 1] = clamp16(r->chunk[k * 2 + 1] + r->psgbuf[k * 2 + 1]);
  }
  r->written += (size_t)r->have;
  r->have = 0;
  r->psg_base += (int64_t)duration;
  return 0;
}

static int advance_to(struct renderer *r, int64_t time, char *err, size_t errlen)
{
  int64_t need = (time + SAMPLE_MCLK - 1) / SAMPLE_MCLK;
  int64_t rendered = (int64_t)r->written + r->have;
  if (need <= rendered) return 0;

  size_t count = (size_t)(need - rendered);
  int *batch = malloc(count * 2 * sizeof(*batch));
  if (!batch) {
    snprintf(err, errlen, "out of memory for %zu FM samples", count);
    return -1;
  }
  YM2612Update(batch, (int)count);

  for (size_t i = 0; i < count; i++) {
    if (r->have == CHUNK_SAMPLES && flush_chunk(r, err, errlen)) {
      free(batch);
      return -1;
    }
    r->chunk[r->have * 2 + 0] = batch[i * 2 + 0];
    r->chunk[r->have * 2 + 1] = batch[i * 2 + 1];
    r->have++;
  }
  free(batch);
  return 0;
}

static int render_text(const char *text, const struct options *opt, struct result *out,
                       char *err, size_t errlen)
{
  struct event *events = NULL;
  size_t event_count = 0;
  int64_t end_time = 0;

  memset(out, 0, sizeof(*out));
  if (parse_log(text, &events, &event_count, &end_time, err, errlen)) return -1;

  size_t total = (size_t)((end_time + SAMPLE_MCLK - 1) / SAMPLE_MCLK);
  out->samples = calloc(total ? total * 2 : 1, sizeof(int16_t));
  if (!out->samples) {
    free(events);
    snprintf(err, errlen, "out of memory for %zu samples", total);
    return -1;
  }
  out->count = total;

  struct renderer r;
  memset(&r, 0, sizeof(r));
  r.out = out->samples;
  r.out_count = total;

  config.hq_psg = 1;
  config.psg_preamp = opt->psg_preamp;
  YM2612Init();
  YM2612Config(opt->chip_type);
  YM2612ResetChip();
  psg_init(PSG_INTEGRATED);
  psg_reset();
  psg_config(0, (unsigned)opt->psg_preamp, 0xff);

  r.blip = blip_new(CHUNK_SAMPLES + 16);
  if (!r.blip) {
    free(events);
    snprintf(err, errlen, "cannot allocate PSG resampler");
    return -1;
  }
  blip_set_rates(r.blip, (double)SAMPLE_MCLK, 1.0);
  snd.blips[0] = r.blip;

  for (size_t i = 0; i < event_count; i++) {
    struct event *e = &events[i];
    if (e->kind == EV_YM && (e->port & 1) == 0) {
      YM2612Write((unsigned)e->port, (unsigned)e->value);
      continue;
    }
    if (advance_to(&r, e->time, err, errlen)) {
      blip_delete(r.blip);
      free(events);
      return -1;
    }
    if (e->kind == EV_YM) {
      YM2612Write((unsigned)e->port, (unsigned)e->value);
      if (opt->chip_type < YM2612_ENHANCED)
        r.busy_until = ((e->time + SAMPLE_MCLK - 1) / SAMPLE_MCLK + 32) * SAMPLE_MCLK;
    } else if (e->kind == EV_PSG) {
      int64_t rel = e->time - r.psg_base;
      if (rel < 0 || rel > (int64_t)CHUNK_SAMPLES * SAMPLE_MCLK + SAMPLE_MCLK) {
        snprintf(err, errlen, "internal PSG timestamp error at %lld", (long long)e->time);
        blip_delete(r.blip);
        free(events);
        return -1;
      }
      psg_write((unsigned)rel, (unsigned)e->value);
    } else {
      unsigned status = YM2612Read();
      if (opt->chip_type < YM2612_ENHANCED && e->time < r.busy_until) status |= 0x80;
      if (line_buffer_add(&r.status, "%lld %02x\n", (long long)e->time, status)) {
        snprintf(err, errlen, "out of memory for status log");
        blip_delete(r.blip);
        free(events);
        return -1;
      }
    }
  }

  if (advance_to(&r, end_time, err, errlen)) {
    blip_delete(r.blip);
    free(events);
    return -1;
  }
  if (flush_chunk(&r, err, errlen)) {
    blip_delete(r.blip);
    free(events);
    return -1;
  }
  blip_delete(r.blip);
  snd.blips[0] = NULL;
  free(events);

  out->status = r.status.data;
  out->status_len = r.status.len;

  uint64_t hash = 1469598103934665603ULL;
  for (size_t i = 0; i < out->count * 2; i++) {
    uint16_t v = (uint16_t)out->samples[i];
    hash ^= (uint8_t)(v & 0xff);
    hash *= 1099511628211ULL;
    hash ^= (uint8_t)(v >> 8);
    hash *= 1099511628211ULL;
  }
  out->hash = hash;
  return 0;
}

static void free_result(struct result *r)
{
  free(r->samples);
  free(r->status);
  memset(r, 0, sizeof(*r));
}

static int write_raw(const char *path, const struct result *r, char *err, size_t errlen)
{
  FILE *f = fopen(path, "wb");
  if (!f) { snprintf(err, errlen, "cannot open %s: %s", path, strerror(errno)); return -1; }
  for (size_t i = 0; i < r->count * 2; i++) {
    uint16_t v = (uint16_t)r->samples[i];
    unsigned char bytes[2] = { (unsigned char)(v & 0xff), (unsigned char)(v >> 8) };
    if (fwrite(bytes, 1, 2, f) != 2) {
      snprintf(err, errlen, "write failed: %s", strerror(errno));
      fclose(f);
      return -1;
    }
  }
  fclose(f);
  return 0;
}

static int write_wav(const char *path, const struct result *r, char *err, size_t errlen)
{
  FILE *f = fopen(path, "wb");
  if (!f) { snprintf(err, errlen, "cannot open %s: %s", path, strerror(errno)); return -1; }
  uint32_t data_size = (uint32_t)(r->count * 4);
  uint32_t rate = OUTPUT_RATE;
  uint32_t byte_rate = rate * 4;
  unsigned char h[44];
  memcpy(h + 0, "RIFF", 4);
  uint32_t chunk = 36 + data_size;
  h[4] = chunk & 0xff; h[5] = (chunk >> 8) & 0xff; h[6] = (chunk >> 16) & 0xff; h[7] = chunk >> 24;
  memcpy(h + 8, "WAVEfmt ", 8);
  h[16] = 16; h[17] = 0; h[18] = 0; h[19] = 0;
  h[20] = 1; h[21] = 0;
  h[22] = 2; h[23] = 0;
  h[24] = rate & 0xff; h[25] = (rate >> 8) & 0xff; h[26] = (rate >> 16) & 0xff; h[27] = rate >> 24;
  h[28] = byte_rate & 0xff; h[29] = (byte_rate >> 8) & 0xff; h[30] = (byte_rate >> 16) & 0xff; h[31] = byte_rate >> 24;
  h[32] = 4; h[33] = 0;
  h[34] = 16; h[35] = 0;
  memcpy(h + 36, "data", 4);
  h[40] = data_size & 0xff; h[41] = (data_size >> 8) & 0xff; h[42] = (data_size >> 16) & 0xff; h[43] = data_size >> 24;
  if (fwrite(h, 1, sizeof(h), f) != sizeof(h)) {
    snprintf(err, errlen, "write failed: %s", strerror(errno));
    fclose(f);
    return -1;
  }
  for (size_t i = 0; i < r->count * 2; i++) {
    uint16_t v = (uint16_t)r->samples[i];
    unsigned char bytes[2] = { (unsigned char)(v & 0xff), (unsigned char)(v >> 8) };
    if (fwrite(bytes, 1, 2, f) != 2) {
      snprintf(err, errlen, "write failed: %s", strerror(errno));
      fclose(f);
      return -1;
    }
  }
  fclose(f);
  return 0;
}

static char *read_file(const char *path, char *err, size_t errlen)
{
  FILE *f = fopen(path, "rb");
  if (!f) { snprintf(err, errlen, "cannot open %s: %s", path, strerror(errno)); return NULL; }
  if (fseek(f, 0, SEEK_END)) { fclose(f); snprintf(err, errlen, "cannot seek %s", path); return NULL; }
  long size = ftell(f);
  if (size < 0) { fclose(f); snprintf(err, errlen, "cannot size %s", path); return NULL; }
  rewind(f);
  char *text = malloc((size_t)size + 1);
  if (!text) { fclose(f); snprintf(err, errlen, "out of memory"); return NULL; }
  if (fread(text, 1, (size_t)size, f) != (size_t)size) {
    free(text); fclose(f); snprintf(err, errlen, "cannot read %s", path); return NULL;
  }
  text[size] = 0;
  fclose(f);
  return text;
}

static int write_text(const char *path, const char *text, size_t len, char *err, size_t errlen)
{
  if (!path) return 0;
  FILE *f = fopen(path, "wb");
  if (!f) { snprintf(err, errlen, "cannot open %s: %s", path, strerror(errno)); return -1; }
  if (len && fwrite(text, 1, len, f) != len) {
    snprintf(err, errlen, "write failed: %s", strerror(errno));
    fclose(f);
    return -1;
  }
  fclose(f);
  return 0;
}

static const char *base_name(const char *path)
{
  const char *slash = strrchr(path, '/');
  return slash ? slash + 1 : path;
}

static void usage(FILE *f)
{
  fprintf(f,
    "usage: ymref --log FILE [options]\n"
    "\n"
    "Reads a chip register-write log and writes signed 16-bit little-endian\n"
    "stereo samples at 53693175/1008 = 53267.04 Hz (NTSC master clock 53693175).\n"
    "FM core: the reference's default, MAME-derived OPN2 compiled from $GPGX_SRC,\n"
    "chip type discrete; PSG: the integrated ASIC variant.  With that default an\n"
    "idle chip is +768 on both sides (the discrete ladder floor), not zero; use\n"
    "--chip-type enhanced for an exact-zero idle output.\n"
    "\n"
    "Log syntax, one event per line, times in master clock cycles:\n"
    "  <time> ym <port 0-3> <value 0-255>\n"
    "  <time> psg <value 0-255>\n"
    "  <time> status                  (read the YM status byte; tool extension)\n"
    "  end <time>\n"
    "Events are applied in file order.  A data-port write at time t is applied\n"
    "after the chip samples that start before t; it affects the sample at\n"
    "index ceil(t/1008) and later.  The output has ceil(end/1008) samples.\n"
    "\n"
    "options:\n"
    "  --log FILE            input log (required)\n"
    "  --out FILE            raw samples to FILE\n"
    "  --wav FILE            WAV (16-bit stereo, 53267 Hz) to FILE\n"
    "  --status-log FILE     one line '<time> <hex byte>' per status event\n"
    "  --chip-type TYPE      discrete (reference default), integrated, enhanced\n"
    "  --psg-preamp N        PSG preamplifier percentage (reference uses 150)\n"
    "  --channels            rejected: the reference FM core mixes six channels\n"
    "  --selftest            run the built-in checks, print PASS/FAIL\n"
    "  --help\n");
}

static int compare_ll(const void *a, const void *b)
{
  int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
  return (x > y) - (x < y);
}

static int count_crossings(const int16_t *s, size_t first, size_t last, int mid)
{
  int crossings = 0;
  int prev = 0;
  for (size_t i = first; i < last; i++) {
    int v = (int)s[i * 2] - mid;
    int sign = v > 0 ? 1 : (v < 0 ? -1 : 0);
    if (sign == 0) continue;
    if (prev && sign != prev) crossings++;
    prev = sign;
  }
  return crossings;
}

static int plateau_value(const int16_t *s, size_t first, size_t last, int *value)
{
  int64_t *tmp = malloc((last - first) * sizeof(*tmp));
  if (!tmp) return -1;
  for (size_t i = first; i < last; i++) tmp[i - first] = s[i * 2];
  qsort(tmp, last - first, sizeof(*tmp), compare_ll);
  int64_t median = tmp[(last - first) / 2];
  free(tmp);
  for (size_t i = first; i < last; i++) {
    if (s[i * 2] != median) return -1;
    if (s[i * 2 + 1] != median) return -1;
  }
  *value = (int)median;
  return 0;
}

struct log_builder {
  struct line_buffer b;
};

static void lb_add(struct log_builder *l, const char *format, ...)
{
  va_list ap;
  va_start(ap, format);
  int need = vsnprintf(NULL, 0, format, ap);
  va_end(ap);
  if (need < 0) return;
  if (l->b.len + (size_t)need + 1 > l->b.cap) {
    size_t cap = l->b.cap ? l->b.cap : 4096;
    while (cap < l->b.len + (size_t)need + 1) cap *= 2;
    l->b.data = realloc(l->b.data, cap);
    l->b.cap = cap;
  }
  va_start(ap, format);
  vsnprintf(l->b.data + l->b.len, (size_t)need + 1, format, ap);
  va_end(ap);
  l->b.len += (size_t)need;
}

static int test_failed(const char *name, const char *why)
{
  fprintf(stderr, "FAIL: check-ym-oracle %s: %s\n", name, why);
  return -1;
}

#define CHECK(cond, name, why) do { if (!(cond)) return test_failed((name), (why)); } while (0)

static void emit_ym_pair(struct log_builder *l, int64_t t, int reg, int value)
{
  lb_add(l, "%lld ym 0 %d\n%lld ym 1 %d\n", (long long)t, reg, (long long)t + 12, value);
}

static int selftest(void)
{
  char err[512];
  int cases = 0;
  struct result r;

  {
    struct options o = { YM2612_ENHANCED, 150, 0 };
    if (render_text("end 2000000\n", &o, &r, err, sizeof(err))) return test_failed("silence_enhanced", err);
    int nonzero = 0;
    for (size_t i = 0; i < r.count * 2; i++) if (r.samples[i]) nonzero++;
    int ok = nonzero == 0 && r.count == 1985;
    fprintf(stdout, "case silence_enhanced_zero: samples=%zu nonzero=%d\n", r.count, nonzero);
    free_result(&r);
    CHECK(ok, "silence_enhanced_zero", "expected 1985 zero samples");
    cases++;
  }

  {
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text("end 2000000\n", &o, &r, err, sizeof(err))) return test_failed("silence_default", err);
    int floor_value = 0, bad = 0;
    if (r.count) { floor_value = r.samples[0]; }
    for (size_t i = 0; i < r.count * 2; i++) if (r.samples[i] != floor_value) bad++;
    fprintf(stdout, "case silence_default_floor: samples=%zu floor=%d varying=%d\n", r.count, floor_value, bad);
    free_result(&r);
    CHECK(bad == 0 && floor_value == 768, "silence_default_floor",
          "expected a constant +768 ladder floor (reference discrete chip)");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    emit_ym_pair(&l, 0, 0xB0, 0x07);
    emit_ym_pair(&l, 1000, 0xB4, 0xC0);
    emit_ym_pair(&l, 2000, 0x30, 0x01);
    emit_ym_pair(&l, 3000, 0x40, 0x00);
    emit_ym_pair(&l, 4000, 0x44, 0x7F);
    emit_ym_pair(&l, 5000, 0x48, 0x7F);
    emit_ym_pair(&l, 6000, 0x4C, 0x7F);
    emit_ym_pair(&l, 7000, 0x50, 0x1F);
    emit_ym_pair(&l, 8000, 0x60, 0x00);
    emit_ym_pair(&l, 9000, 0x70, 0x00);
    emit_ym_pair(&l, 10000, 0x80, 0x0F);
    emit_ym_pair(&l, 11000, 0xA4, 0x24);
    emit_ym_pair(&l, 12000, 0xA0, 0x3A);
    int64_t key_on = 2000 * SAMPLE_MCLK;
    int64_t key_off = 1000 * (int64_t)53693175 / 1000;
    lb_add(&l, "%lld ym 0 0x28\n%lld ym 1 0xF0\n", (long long)key_on, (long long)key_on + 12);
    lb_add(&l, "%lld ym 0 0x28\n%lld ym 1 0x00\n", (long long)key_off, (long long)key_off + 12);
    lb_add(&l, "end 107386350\n");
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("sine_frequency", err);
    size_t first = (size_t)(key_on / SAMPLE_MCLK) + 5000;
    size_t last = (size_t)(key_off / SAMPLE_MCLK) - 5000;
    int16_t min = 32767, max = -32768;
    for (size_t i = first; i < last; i++) { if (r.samples[i * 2] < min) min = r.samples[i * 2]; if (r.samples[i * 2] > max) max = r.samples[i * 2]; }
    int mid = (min + max) / 2;
    int crossings = count_crossings(r.samples, first, last, mid);
    double seconds = (double)(last - first) / (53693175.0 / SAMPLE_MCLK);
    double freq = crossings / (2.0 * seconds);
    double expected = 1082.0 * 16.0 * (53693175.0 / SAMPLE_MCLK) / 2097152.0;
    double rel = (freq - expected) / expected;
    fprintf(stdout, "case sine_frequency: f=%.3f Hz expected=%.3f Hz error=%.3f%% crossings=%d\n",
            freq, expected, rel * 100.0, crossings);
    int64_t last_activity = 0;
    int floor_value = r.samples[(r.count - 1) * 2];
    int threshold = 8;
    for (size_t i = (size_t)(key_off / SAMPLE_MCLK); i < r.count; i++)
      if (abs((int)r.samples[i * 2] - floor_value) > threshold) last_activity = (int64_t)i;
    double release_ms = (double)(last_activity - (int64_t)(key_off / SAMPLE_MCLK)) * 1000.0 / (53693175.0 / SAMPLE_MCLK);
    fprintf(stdout, "case sine_release: last_activity_after_keyoff=%.3f ms\n", release_ms);
    int release_ok = release_ms > 1.0 && release_ms < 30.0;
    free_result(&r);
    free(l.b.data);
    CHECK(fabs(rel) < 0.005, "sine_frequency", "zero-crossing frequency is outside 0.5%");
    CHECK(release_ok, "sine_release", "key-off did not settle in 1..30 ms (RR=15)");
    cases += 2;
  }

  {
    struct log_builder l = { {0} };
    emit_ym_pair(&l, 0, 0x2B, 0x80);
    int64_t t1 = 10 * SAMPLE_MCLK, t2 = 200 * SAMPLE_MCLK, t3 = 400 * SAMPLE_MCLK, t4 = 600 * SAMPLE_MCLK;
    emit_ym_pair(&l, t1, 0x2A, 0xC0);
    emit_ym_pair(&l, t2, 0x2A, 0xE0);
    emit_ym_pair(&l, t3, 0x2A, 0x40);
    emit_ym_pair(&l, t4, 0x2A, 0x20);
    int64_t end = 800 * SAMPLE_MCLK;
    lb_add(&l, "end %lld\n", (long long)end);
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("dac_levels", err);
    int v1, v2, v3, v4;
    int ok1 = plateau_value(r.samples, (size_t)((t1 + 5 * SAMPLE_MCLK) / SAMPLE_MCLK), (size_t)(t2 / SAMPLE_MCLK), &v1) == 0;
    int ok2 = plateau_value(r.samples, (size_t)((t2 + 5 * SAMPLE_MCLK) / SAMPLE_MCLK), (size_t)(t3 / SAMPLE_MCLK), &v2) == 0;
    int ok3 = plateau_value(r.samples, (size_t)((t3 + 5 * SAMPLE_MCLK) / SAMPLE_MCLK), (size_t)(t4 / SAMPLE_MCLK), &v3) == 0;
    int ok4 = plateau_value(r.samples, (size_t)((t4 + 5 * SAMPLE_MCLK) / SAMPLE_MCLK), r.count, &v4) == 0;
    int expect1 = 4096 + 768, expect2 = 6144 + 768, expect3 = -4096 + 544, expect4 = -6144 + 544;
    fprintf(stdout, "case dac_levels: %d %d %d %d (expected %d %d %d %d) diff=%d\n",
            v1, v2, v3, v4, expect1, expect2, expect3, expect4, v2 - v1);
    free_result(&r);
    free(l.b.data);
    CHECK(ok1 && ok2 && ok3 && ok4 && v1 == expect1 && v2 == expect2 && v3 == expect3 && v4 == expect4 &&
          v2 - v1 == 2048 && v4 - v3 == -2048, "dac_levels",
          "DAC plateau level or step does not match (v-128)<<6 plus ladder");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    lb_add(&l, "0 psg 0x84\n0 psg 0x06\n0 psg 0x90\n0 psg 0x00\n");
    int64_t end = 26846587;
    lb_add(&l, "end %lld\n", (long long)end);
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("psg_tone", err);
    size_t first = r.count / 25, last = r.count - r.count / 25;
    int crossings = count_crossings(r.samples, first, last, 0);
    double seconds = (double)(last - first) / (53693175.0 / SAMPLE_MCLK);
    double freq = crossings / (2.0 * seconds);
    double expected = 53693175.0 / (480.0 * 100.0);
    double rel = (freq - expected) / expected;
    fprintf(stdout, "case psg_tone_frequency: f=%.3f Hz expected=%.3f Hz error=%.3f%% crossings=%d\n",
            freq, expected, rel * 100.0, crossings);
    free_result(&r);
    free(l.b.data);
    CHECK(fabs(rel) < 0.005, "psg_tone_frequency", "PSG zero-crossing frequency is outside 0.5%");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    lb_add(&l, "0 psg 0x84\n0 psg 0x06\n0 psg 0x90\n0 psg 0x00\n");
    emit_ym_pair(&l, 0, 0xB0, 0x07);
    emit_ym_pair(&l, 1000, 0xB4, 0xC0);
    emit_ym_pair(&l, 2000, 0x30, 0x01);
    emit_ym_pair(&l, 3000, 0x40, 0x00);
    emit_ym_pair(&l, 4000, 0x50, 0x1F);
    emit_ym_pair(&l, 5000, 0x80, 0x0F);
    emit_ym_pair(&l, 6000, 0xA4, 0x24);
    emit_ym_pair(&l, 7000, 0xA0, 0x3A);
    lb_add(&l, "10000 ym 0 0x28\n10012 ym 1 0xF0\n");
    lb_add(&l, "end 5000000\n");
    struct options o = { YM2612_DISCRETE, 150, 0 };
    struct result a, b;
    if (render_text(l.b.data, &o, &a, err, sizeof(err))) return test_failed("deterministic", err);
    if (render_text(l.b.data, &o, &b, err, sizeof(err))) return test_failed("deterministic", err);
    int same = a.count == b.count && !memcmp(a.samples, b.samples, a.count * 2 * sizeof(int16_t));
    fprintf(stdout, "case deterministic: hash1=%016llx hash2=%016llx equal=%d\n",
            (unsigned long long)a.hash, (unsigned long long)b.hash, same);
    free_result(&a); free_result(&b);
    free(l.b.data);
    CHECK(same, "deterministic", "two renders differ");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    emit_ym_pair(&l, 0, 0x27, 0x05);
    lb_add(&l, "10080 status\n");
    lb_add(&l, "40000 status\n");
    lb_add(&l, "1032192 status\n");
    lb_add(&l, "1032193 status\n");
    lb_add(&l, "end 1100000\n");
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("timer_a", err);
    fprintf(stdout, "case status_timer_a:\n%s", r.status ? r.status : "");
    int ok = r.status && strstr(r.status, "1032192 00") && strstr(r.status, "1032193 01") &&
             strstr(r.status, "10080 80") && strstr(r.status, "40000 00");
    free_result(&r);
    free(l.b.data);
    CHECK(ok, "status_timer_a", "timer A flag timing or busy bit differs from the documented schedule");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    emit_ym_pair(&l, 0, 0x26, 0x00);
    emit_ym_pair(&l, 3000, 0x27, 0x0A);
    lb_add(&l, "4130784 status\n");
    lb_add(&l, "4130785 status\n");
    lb_add(&l, "end 4200000\n");
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("timer_b", err);
    fprintf(stdout, "case status_timer_b:\n%s", r.status ? r.status : "");
    int ok = r.status && strstr(r.status, "4130784 00") && strstr(r.status, "4130785 02");
    free_result(&r);
    free(l.b.data);
    CHECK(ok, "status_timer_b", "timer B flag timing differs from (256-period)*16 samples");
    cases++;
  }

  {
    struct log_builder l = { {0} };
    emit_ym_pair(&l, 0, 0x30, 0x01);
    lb_add(&l, "33263 status\n");
    lb_add(&l, "33264 status\n");
    lb_add(&l, "end 40000\n");
    struct options o = { YM2612_DISCRETE, 150, 0 };
    if (render_text(l.b.data, &o, &r, err, sizeof(err))) return test_failed("busy", err);
    fprintf(stdout, "case busy_flag:\n%s", r.status ? r.status : "");
    int ok = r.status && strstr(r.status, "33263 80") && strstr(r.status, "33264 00");
    free_result(&r);
    free(l.b.data);
    CHECK(ok, "busy_flag", "busy flag does not end 32 sample periods after a data-port write");
    cases++;
  }

  fprintf(stdout, "PASS: check-ym-oracle cases=%d\n", cases);
  return 0;
}

int main(int argc, char **argv)
{
  const char *log_path = NULL, *out_path = NULL, *wav_path = NULL, *status_path = NULL;
  struct options opt = { YM2612_DISCRETE, 150, 0 };
  int do_selftest = 0;
  char err[512];

  static const struct option long_options[] = {
    { "log", required_argument, NULL, 'l' },
    { "out", required_argument, NULL, 'o' },
    { "wav", required_argument, NULL, 'w' },
    { "status-log", required_argument, NULL, 's' },
    { "chip-type", required_argument, NULL, 'c' },
    { "psg-preamp", required_argument, NULL, 'p' },
    { "channels", no_argument, NULL, 'C' },
    { "selftest", no_argument, NULL, 'T' },
    { "help", no_argument, NULL, 'h' },
    { NULL, 0, NULL, 0 },
  };

  int c;
  while ((c = getopt_long(argc, argv, "l:o:w:s:c:p:CTh", long_options, NULL)) != -1) {
    switch (c) {
      case 'l': log_path = optarg; break;
      case 'o': out_path = optarg; break;
      case 'w': wav_path = optarg; break;
      case 's': status_path = optarg; break;
      case 'c':
        if (!strcmp(optarg, "discrete")) opt.chip_type = YM2612_DISCRETE;
        else if (!strcmp(optarg, "integrated")) opt.chip_type = YM2612_INTEGRATED;
        else if (!strcmp(optarg, "enhanced")) opt.chip_type = YM2612_ENHANCED;
        else { fprintf(stderr, "ymref: unknown chip type '%s'\n", optarg); return 2; }
        break;
      case 'p': {
        long v;
        if (parse_long(optarg, &v) || v < 0 || v > 1000) { fprintf(stderr, "ymref: bad preamp '%s'\n", optarg); return 2; }
        opt.psg_preamp = (int)v;
        break;
      }
      case 'C':
        opt.channels = 1;
        break;
      case 'T': do_selftest = 1; break;
      case 'h': usage(stdout); return 0;
      default: usage(stderr); return 2;
    }
  }
  if (optind < argc) { fprintf(stderr, "ymref: unexpected argument '%s'\n", argv[optind]); return 2; }

  if (do_selftest) return selftest() ? 1 : 0;

  if (opt.channels) {
    fprintf(stderr,
      "ymref: --channels is not supported: the reference's MAME OPN2 core accumulates\n"
      "all six channels into two stereo values before returning, so per-channel output\n"
      "would require modifying the core.  The compiled-in Nuked OPN2 core (LGPL) is not\n"
      "the reference's default and is not used by this tool.\n");
    return 2;
  }
  if (!log_path) { usage(stderr); return 2; }

  char *text = read_file(log_path, err, sizeof(err));
  if (!text) { fprintf(stderr, "ymref: %s\n", err); return 1; }
  struct result r;
  if (render_text(text, &opt, &r, err, sizeof(err))) {
    fprintf(stderr, "ymref: %s: %s\n", log_path, err);
    free(text);
    return 1;
  }
  free(text);

  if (out_path && write_raw(out_path, &r, err, sizeof(err))) { fprintf(stderr, "ymref: %s\n", err); free_result(&r); return 1; }
  if (wav_path && write_wav(wav_path, &r, err, sizeof(err))) { fprintf(stderr, "ymref: %s\n", err); free_result(&r); return 1; }
  if (write_text(status_path, r.status, r.status_len, err, sizeof(err))) { fprintf(stderr, "ymref: %s\n", err); free_result(&r); return 1; }

  fprintf(stdout, "%s samples=%zu rate=%d hash=%016llx\n",
          base_name(log_path), r.count, OUTPUT_RATE, (unsigned long long)r.hash);
  free_result(&r);
  return 0;
}
