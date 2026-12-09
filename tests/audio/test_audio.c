#define _POSIX_C_SOURCE 200809L

#include "audio.h"
#include "psg.h"

#include <math.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define TWO_PI 6.28318530717958647692

static unsigned cases_run;
static unsigned cases_failed;

#define REQUIRE(cond, message) do { \
  if (!(cond)) { printf("NOT OK %s: %s\n", name, message); return 1; } \
} while (0)

static void psg_silence(struct psg *psg)
{
  for (unsigned i = 0; i < 4; i++)
    psg_write(psg, (uint8_t)(0x80 | ((i * 2 + 1) << 4) | 15), 0);
}

static void psg_set_tone(struct psg *psg, unsigned channel, uint16_t period, uint8_t attenuation)
{
  psg_write(psg, (uint8_t)(0x80 | ((channel * 2) << 4) | (period & 15)), 0);
  psg_write(psg, (uint8_t)((period >> 4) & 0x3F), 0);
  psg_write(psg, (uint8_t)(0x80 | ((channel * 2 + 1) << 4) | attenuation), 0);
}

static void psg_capture(struct psg *psg, int16_t *out, size_t samples)
{
  uint64_t start = psg->next_sample_mclk;

  psg_run_until(psg, start + (uint64_t)samples * PSG_MCYCLE_MCLK, out, samples);
}

static double psg_zero_cross_frequency(const int16_t *samples, size_t count)
{
  size_t crossings = 0;
  int previous = samples[0] > 0 ? 1 : samples[0] < 0 ? -1 : 0;

  for (size_t i = 1; i < count; i++) {
    int current = samples[i] > 0 ? 1 : samples[i] < 0 ? -1 : 0;
    if (current && previous && current != previous) crossings++;
    if (current) previous = current;
  }
  return (double)crossings * PSG_MASTER_CLOCK /
         (2.0 * (double)count * PSG_MCYCLE_MCLK);
}

static int test_tone_frequency(const char *name, uint16_t period, double expected)
{
  struct psg psg;
  size_t count = (size_t)period * 400 + (period < 500 ? 2000 : 100);
  int16_t *buffer = malloc(count * sizeof(int16_t));
  double measured;

  REQUIRE(buffer != NULL, "allocation");
  psg_reset(&psg);
  psg_silence(&psg);
  psg_set_tone(&psg, 0, period, 0);
  psg_capture(&psg, buffer, count);
  measured = psg_zero_cross_frequency(buffer, count);
  free(buffer);
  REQUIRE(fabs(measured / expected - 1.0) < 0.005, "frequency outside 0.5 percent");
  return 0;
}

static int test_period_one(const char *name)
{
  return test_tone_frequency(name, 1, PSG_MASTER_CLOCK / (480.0 * 1.0));
}

static int test_period_16(const char *name)
{
  return test_tone_frequency(name, 16, PSG_MASTER_CLOCK / (480.0 * 16.0));
}

static int test_period_100(const char *name)
{
  return test_tone_frequency(name, 100, PSG_MASTER_CLOCK / (480.0 * 100.0));
}

static int test_period_254(const char *name)
{
  return test_tone_frequency(name, 254, PSG_MASTER_CLOCK / (480.0 * 254.0));
}

static int test_period_1000(const char *name)
{
  return test_tone_frequency(name, 1000, PSG_MASTER_CLOCK / (480.0 * 1000.0));
}

static int test_period_zero(const char *name)
{
  struct psg zero, one;
  int16_t a[1000], b[1000];

  psg_reset(&zero);
  psg_silence(&zero);
  psg_set_tone(&zero, 0, 0, 0);
  psg_capture(&zero, a, 1000);

  psg_reset(&one);
  psg_silence(&one);
  psg_set_tone(&one, 0, 1, 0);
  psg_capture(&one, b, 1000);

  REQUIRE(memcmp(a, b, sizeof a) == 0, "period 0 differs from period 1");
  return 0;
}

static int test_volume(const char *name)
{
  struct psg psg;
  int16_t buffer[1000];

  for (unsigned attenuation = 0; attenuation <= 14; attenuation++) {
    int peak = 0;
    psg_reset(&psg);
    psg_silence(&psg);
    psg_set_tone(&psg, 0, 100, (uint8_t)attenuation);
    psg_capture(&psg, buffer, 1000);
    for (size_t i = 0; i < 1000; i++) {
      int value = buffer[i] < 0 ? -buffer[i] : buffer[i];
      if (value > peak) peak = value;
    }
    REQUIRE(peak == psg_volume_gain((uint8_t)attenuation), "peak differs from table");
    if (attenuation > 0) {
      double step = 20.0 * log10((double)psg_volume_gain((uint8_t)attenuation) /
                                 (double)psg_volume_gain(0));
      REQUIRE(fabs(step + 2.0 * (double)attenuation) < 0.05, "attenuation step");
    }
  }
  return 0;
}

static int test_write_ahead(const char *name)
{
  static struct psg ahead, step;
  static int16_t a[4000], b[4000];
  uint64_t t = 1500 * (uint64_t)PSG_MCYCLE_MCLK + 17;

  psg_reset(&ahead);
  psg_set_tone(&ahead, 0, 40, 0);
  psg_write(&ahead, 0x92, t);
  REQUIRE(ahead.pending_count == 1501 && ahead.dropped_samples == 0,
          "a write ahead of the output did not synthesise up to its time");
  REQUIRE(psg_samples_until(&ahead, 4000 * (uint64_t)PSG_MCYCLE_MCLK) == 4000,
          "sample count ignores the pending samples");
  psg_run_until(&ahead, 4000 * (uint64_t)PSG_MCYCLE_MCLK, a, 4000);

  psg_reset(&step);
  psg_set_tone(&step, 0, 40, 0);
  psg_run_until(&step, t, b, 1501);
  psg_write(&step, 0x92, t);
  psg_run_until(&step, 4000 * (uint64_t)PSG_MCYCLE_MCLK, b + 1501, 4000 - 1501);
  REQUIRE(memcmp(a, b, sizeof a) == 0, "write ahead differs from render-then-write");
  REQUIRE(a[1400] == psg_volume_gain(0) || a[1400] == -psg_volume_gain(0),
          "level before the write is wrong");
  REQUIRE(a[1600] == psg_volume_gain(2) || a[1600] == -psg_volume_gain(2),
          "level after the write is wrong");

  psg_write(&step, 0x9F, 10);
  psg_run_until(&step, 4001 * (uint64_t)PSG_MCYCLE_MCLK, b, 1);
  REQUIRE(b[0] == 0, "a write behind the output does not apply to the next sample");
  return 0;
}

static int test_silence(const char *name)
{
  struct psg psg;
  int16_t buffer[500];

  psg_reset(&psg);
  psg_silence(&psg);
  psg_capture(&psg, buffer, 500);
  for (size_t i = 0; i < 500; i++) REQUIRE(buffer[i] == 0, "not silent at attenuation 15");
  return 0;
}

static uint16_t noise_step(uint16_t state, int white)
{
  uint16_t feedback = white ? (uint16_t)((state ^ (state >> 3)) & 1) : (uint16_t)(state & 1);

  return (uint16_t)((state >> 1) | (feedback << 15));
}

static int noise_sequence(const char *name, int white, size_t shifts, uint8_t *bits)
{
  struct psg psg;
  size_t samples = 16 + 32 * (shifts - 1) + 1;
  int16_t *buffer = malloc(samples * sizeof(int16_t));
  uint16_t state = 0x8000;

  REQUIRE(buffer != NULL, "allocation");
  psg_reset(&psg);
  psg_silence(&psg);
  psg_write(&psg, 0xE0 | (white ? 0x04 : 0x00), 0);
  psg_write(&psg, 0xF0, 0);
  psg_capture(&psg, buffer, samples);

  for (size_t k = 0; k < shifts; k++) {
    size_t index = 16 + 32 * k;
    state = noise_step(state, white);
    bits[k] = (uint8_t)(buffer[index] > 0 ? 1 : 0);
    if (bits[k] != (state & 1)) {
      free(buffer);
      printf("NOT OK %s: mismatch at shift %zu\n", name, k);
      return 1;
    }
  }
  free(buffer);
  return 0;
}

static int repeats_at(const uint8_t *bits, size_t count, size_t period)
{
  for (size_t i = 0; i + period < count; i++)
    if (bits[i] != bits[i + period]) return 0;
  return 1;
}

static int test_noise_white(const char *name)
{
  enum { SHIFTS = 60000 };
  uint8_t *bits = malloc(SHIFTS);

  REQUIRE(bits != NULL, "allocation");
  REQUIRE(noise_sequence(name, 1, SHIFTS, bits) == 0, "sequence mismatch");
  REQUIRE(repeats_at(bits, SHIFTS, 57337) != 0, "white sequence does not repeat at 57337");
  REQUIRE(repeats_at(bits, SHIFTS, 8191) == 0, "white sequence repeats at 8191");
  REQUIRE(repeats_at(bits, SHIFTS, 7) == 0, "white sequence repeats at 7");
  free(bits);
  return 0;
}

static int test_noise_periodic(const char *name)
{
  uint8_t bits[48];
  unsigned ones = 0;

  REQUIRE(noise_sequence(name, 0, 48, bits) == 0, "sequence mismatch");
  REQUIRE(repeats_at(bits, 48, 16) != 0, "periodic sequence does not repeat at 16");
  for (size_t period = 1; period < 16; period++)
    REQUIRE(repeats_at(bits, 48, period) == 0, "periodic sequence repeats early");
  for (size_t i = 0; i < 16; i++) ones += bits[i];
  REQUIRE(ones == 1, "periodic sequence is not a 1/16 duty pattern");
  return 0;
}

static int test_latch(const char *name)
{
  struct psg psg;
  int16_t buffer[1000];
  int peak = 0;

  psg_reset(&psg);
  psg_silence(&psg);
  psg_set_tone(&psg, 0, 100, 0);
  psg_write(&psg, 0x90, 0);
  psg_write(&psg, 0x07, 0);
  psg_capture(&psg, buffer, 1000);
  for (size_t i = 0; i < 1000; i++) {
    int value = buffer[i] < 0 ? -buffer[i] : buffer[i];
    if (value > peak) peak = value;
  }
  REQUIRE(peak == psg_volume_gain(7), "data byte after volume latch not applied");
  return 0;
}

static void deterministic_capture(int16_t *out, size_t count)
{
  struct psg psg;

  psg_reset(&psg);
  psg_silence(&psg);
  psg_set_tone(&psg, 0, 123, 3);
  psg_write(&psg, 0xE4, 0);
  psg_write(&psg, 0xF0, 0);
  psg_capture(&psg, out, count / 2);
  psg_write(&psg, 0x93, (uint64_t)(count / 2) * PSG_MCYCLE_MCLK);
  psg_capture(&psg, out + count / 2, count - count / 2);
}

static int test_deterministic(const char *name)
{
  enum { COUNT = 20000 };
  int16_t *a = malloc(COUNT * sizeof(int16_t));
  int16_t *b = malloc(COUNT * sizeof(int16_t));

  REQUIRE(a != NULL && b != NULL, "allocation");
  deterministic_capture(a, COUNT);
  deterministic_capture(b, COUNT);
  REQUIRE(memcmp(a, b, COUNT * sizeof(int16_t)) == 0, "output differs between runs");
  free(a);
  free(b);
  return 0;
}

static int mixer_response(int fm, double frequency, double *gain_db)
{
  struct audio_mixer mixer;
  const size_t chunk = fm ? 1024 : 4096;
  const size_t period = fm ? AUDIO_FM_PERIOD_MCLK : AUDIO_PSG_PERIOD_MCLK;
  const double input_rate = (double)AUDIO_MASTER_CLOCK / (double)period;
  const double amplitude = 20000.0;
  const size_t skip = 4800;
  const size_t target = (size_t)(input_rate * 1.25);
  int16_t *in = malloc(chunk * 2 * sizeof(int16_t));
  int16_t *out = malloc(8192 * 2 * sizeof(int16_t));
  size_t generated = 0;
  size_t kept = 0;
  double sum = 0.0;

  if (!in || !out || !audio_mixer_init(&mixer)) {
    free(in);
    free(out);
    return 0;
  }
  audio_mixer_reset(&mixer);
  audio_mixer_set_gain(&mixer, fm ? 0 : 32768, fm ? 32768 : 0);

  while (generated < target) {
    size_t count = chunk;
    if (generated + count > target) count = target - generated;
    for (size_t i = 0; i < count; i++) {
      int16_t value = (int16_t)lrint(amplitude *
                                     sin(TWO_PI * frequency *
                                         (double)(generated + i) / input_rate));
      if (fm) {
        in[2 * i] = value;
        in[2 * i + 1] = value;
      } else {
        in[i] = value;
      }
    }
    if (fm) audio_mixer_push_fm(&mixer, in, count);
    else audio_mixer_push_psg(&mixer, in, count);
    size_t got = audio_mixer_render(&mixer, (uint64_t)count * period, out, 8192);
    for (size_t i = 0; i < got; i++) {
      if (kept + i >= skip) {
        double sample = out[2 * i];
        sum += sample * sample;
      }
    }
    kept += got;
    generated += count;
  }

  double rms = sqrt(sum / (double)(kept - skip));
  *gain_db = 20.0 * log10(rms / (amplitude / sqrt(2.0)));
  audio_mixer_destroy(&mixer);
  free(in);
  free(out);
  return 1;
}

static int test_gain(const char *name, double frequency)
{
  double measured = 0.0;

  REQUIRE(mixer_response(0, frequency, &measured) != 0, "render failed");
  REQUIRE(fabs(measured) < 0.1, "passband gain outside 0.1 dB");
  printf("  gain %.0f Hz: %.4f dB\n", frequency, measured);
  return 0;
}

static int test_gain_1k(const char *name) { return test_gain(name, 1000.0); }
static int test_gain_5k(const char *name) { return test_gain(name, 5000.0); }
static int test_gain_10k(const char *name) { return test_gain(name, 10000.0); }
static int test_gain_15k(const char *name) { return test_gain(name, 15000.0); }
static int test_gain_20k(const char *name) { return test_gain(name, 20000.0); }

static int test_alias(const char *name, double frequency)
{
  double measured = 0.0;

  REQUIRE(mixer_response(0, frequency, &measured) != 0, "render failed");
  REQUIRE(measured < -60.0, "alias rejection below 60 dB");
  printf("  alias %.0f Hz: %.2f dB\n", frequency, measured);
  return 0;
}

static int test_alias_30k(const char *name) { return test_alias(name, 30000.0); }
static int test_alias_40k(const char *name) { return test_alias(name, 40000.0); }

static int test_fm_gain(const char *name)
{
  static const double frequencies[] = { 1000.0, 5000.0, 10000.0, 15000.0, 20000.0 };

  for (size_t i = 0; i < sizeof frequencies / sizeof frequencies[0]; i++) {
    double measured = 0.0;
    REQUIRE(mixer_response(1, frequencies[i], &measured) != 0, "render failed");
    REQUIRE(fabs(measured) < 0.1, "FM passband gain outside 0.1 dB");
    printf("  fm gain %.0f Hz: %.4f dB\n", frequencies[i], measured);
  }
  return 0;
}

static double elapsed_seconds(const struct timespec *start, const struct timespec *end)
{
  return (double)(end->tv_sec - start->tv_sec) +
         (double)(end->tv_nsec - start->tv_nsec) * 1e-9;
}

static int feed_silence(struct audio_mixer *mixer, uint64_t target_mclk)
{
  const size_t psg_capacity = 8192;
  const size_t fm_capacity = 2048;
  const size_t out_capacity = 8192;
  int16_t *psg = calloc(psg_capacity, sizeof(int16_t));
  int16_t *fm = calloc(fm_capacity * 2, sizeof(int16_t));
  int16_t *out = malloc(out_capacity * 2 * sizeof(int16_t));
  uint64_t pushed_psg = 0;
  uint64_t pushed_fm = 0;
  int ok = 0;

  if (!psg || !fm || !out) goto done;
  while (mixer->total_mclk < target_mclk) {
    uint64_t chunk = target_mclk - mixer->total_mclk;
    const uint64_t maximum = (uint64_t)PSG_MCYCLE_MCLK * 4096;
    uint64_t end;
    size_t need_psg;
    size_t need_fm;
    size_t add_psg;
    size_t add_fm;

    if (chunk > maximum) chunk = maximum;
    end = mixer->total_mclk + chunk;
    need_psg = (size_t)((end + PSG_MCYCLE_MCLK - 1) / PSG_MCYCLE_MCLK);
    need_fm = (size_t)((end + AUDIO_FM_PERIOD_MCLK - 1) / AUDIO_FM_PERIOD_MCLK);
    add_psg = need_psg - (size_t)pushed_psg;
    add_fm = need_fm - (size_t)pushed_fm;
    if (add_psg > psg_capacity || add_fm > fm_capacity) goto done;
    audio_mixer_push_psg(mixer, psg, add_psg);
    audio_mixer_push_fm(mixer, fm, add_fm);
    pushed_psg = need_psg;
    pushed_fm = need_fm;
    size_t got = audio_mixer_render(mixer, chunk, out, out_capacity);
    if (got > out_capacity || audio_mixer_pending(mixer) != 0) goto done;
  }
  ok = 1;

done:
  free(psg);
  free(fm);
  free(out);
  return ok;
}

static int test_length_one_second(const char *name)
{
  struct audio_mixer mixer;

  REQUIRE(audio_mixer_init(&mixer) != 0, "mixer init");
  audio_mixer_reset(&mixer);
  REQUIRE(feed_silence(&mixer, AUDIO_MASTER_CLOCK) != 0, "feed failed");
  REQUIRE(audio_mixer_output_count(&mixer) == 48000, "one second is not 48000 samples");
  audio_mixer_destroy(&mixer);
  return 0;
}

static int test_length_one_minute(const char *name)
{
  struct audio_mixer mixer;
  struct timespec start, end;
  const uint64_t minute = (uint64_t)AUDIO_MASTER_CLOCK * 60;
  double cpu;

  REQUIRE(audio_mixer_init(&mixer) != 0, "mixer init");
  audio_mixer_reset(&mixer);
  clock_gettime(CLOCK_MONOTONIC, &start);
  REQUIRE(feed_silence(&mixer, minute) != 0, "feed failed");
  clock_gettime(CLOCK_MONOTONIC, &end);
  cpu = elapsed_seconds(&start, &end);
  REQUIRE(audio_mixer_output_count(&mixer) == 2880000,
          "one minute is not 2880000 samples");
  printf("  resampler: audio 60.000 s, cpu %.3f s, %.1f s audio per cpu s\n",
         cpu, 60.0 / cpu);
  audio_mixer_destroy(&mixer);
  return 0;
}

static int test_mixer_deterministic(const char *name)
{
  struct audio_mixer mixer;
  const size_t frames = 1024;
  int16_t *input = malloc(frames * 2 * sizeof(int16_t));
  int16_t *first = malloc(4096 * 2 * sizeof(int16_t));
  int16_t *second = malloc(4096 * 2 * sizeof(int16_t));
  size_t first_count = 0;
  size_t second_count = 0;
  int ok = 0;

  if (!input || !first || !second || !audio_mixer_init(&mixer)) goto done;
  for (size_t i = 0; i < frames; i++) {
    int16_t v = (int16_t)((i * 7919u) & 0xFFFF);
    input[2 * i] = v;
    input[2 * i + 1] = (int16_t)~v;
  }
  for (unsigned pass = 0; pass < 2; pass++) {
    audio_mixer_reset(&mixer);
    audio_mixer_set_gain(&mixer, 16384, 16384);
    audio_mixer_push_fm(&mixer, input, frames);
    audio_mixer_push_psg(&mixer, input, frames);
    size_t got = audio_mixer_render(&mixer, (uint64_t)frames * AUDIO_PSG_PERIOD_MCLK,
                                    pass ? second : first, 4096);
    if (pass) second_count = got;
    else first_count = got;
  }
  REQUIRE(first_count == second_count, "render counts differ");
  REQUIRE(memcmp(first, second, first_count * 2 * sizeof(int16_t)) == 0,
          "output differs between runs");
  ok = 1;

done:
  if (ok) audio_mixer_destroy(&mixer);
  free(input);
  free(first);
  free(second);
  return ok ? 0 : 1;
}

static int test_ring_overrun(const char *name)
{
  int16_t storage[64 * 2];
  int16_t input[100 * 2];
  int16_t output[64 * 2];
  struct audio_ring ring;

  REQUIRE(audio_ring_init(&ring, storage, 64) != 0, "ring init");
  for (size_t i = 0; i < 100; i++) {
    input[2 * i] = (int16_t)i;
    input[2 * i + 1] = (int16_t)(-i);
  }
  REQUIRE(audio_ring_write(&ring, input, 100) == 64, "write did not stop at capacity");
  REQUIRE(audio_ring_dropped_frames(&ring) == 36, "drop counter");
  REQUIRE(audio_ring_fill(&ring) == 64, "fill");
  REQUIRE(audio_ring_read(&ring, output, 64) == 64, "read count");
  for (size_t i = 0; i < 64; i++) {
    REQUIRE(output[2 * i] == (int16_t)i, "overrun data order");
    REQUIRE(output[2 * i + 1] == (int16_t)(-i), "overrun data order right");
  }
  REQUIRE(audio_ring_fill(&ring) == 0, "ring not drained");
  return 0;
}

static int test_ring_underrun(const char *name)
{
  int16_t storage[128 * 2];
  int16_t input[100 * 2];
  int16_t output[200 * 2];
  struct audio_ring ring;

  REQUIRE(audio_ring_init(&ring, storage, 128) != 0, "ring init");
  for (size_t i = 0; i < 100; i++) {
    input[2 * i] = (int16_t)(1000 + i);
    input[2 * i + 1] = (int16_t)(-1000 - (int16_t)i);
  }
  REQUIRE(audio_ring_write(&ring, input, 100) == 100, "write");
  REQUIRE(audio_ring_read(&ring, output, 200) == 100, "read real count");
  REQUIRE(audio_ring_underrun_frames(&ring) == 100, "underrun frame counter");
  REQUIRE(audio_ring_underrun_events(&ring) == 1, "underrun event counter");
  for (size_t i = 0; i < 100; i++)
    REQUIRE(output[2 * i] == (int16_t)(1000 + i), "underrun real data");
  REQUIRE(output[2 * 100] == 1099, "underrun does not repeat the last sample");
  REQUIRE(output[2 * 199] < output[2 * 100], "underrun does not fade");
  REQUIRE(output[2 * 199] > 0, "underrun faded too fast");
  REQUIRE(audio_ring_read(&ring, output, 200) == 0, "second underrun real count");
  {
    int16_t tail[4000 * 2];
    REQUIRE(audio_ring_read(&ring, tail, 4000) == 0, "tail underrun real count");
    REQUIRE(tail[2 * 3999] == 0 && tail[2 * 3999 + 1] == 0, "fade does not reach silence");
  }
  return 0;
}

struct stress {
  struct audio_ring ring;
  uint32_t total;
  uint32_t accepted;
  uint32_t requested;
  uint64_t producer_checksum;
  uint64_t consumer_checksum;
  _Atomic uint32_t accepted_final;
  _Atomic int done;
};

static void *stress_producer(void *argument)
{
  struct stress *stress = argument;
  int16_t block[128 * 2];
  uint32_t index = 0;
  uint32_t random = 0x12345;

  while (index < stress->total) {
    random = random * 1103515245u + 12345u;
    size_t count = 1 + (random >> 16) % 96;
    if (count > stress->total - index) count = stress->total - index;
    for (size_t i = 0; i < count; i++) {
      uint32_t frame = index + (uint32_t)i;
      block[2 * i] = (int16_t)(frame * 2654435761u >> 16);
      block[2 * i + 1] = (int16_t)(frame ^ 0x5A5Au);
    }
    size_t written = audio_ring_write(&stress->ring, block, count);
    for (size_t i = 0; i < written; i++) {
      stress->producer_checksum = stress->producer_checksum * 1000003u +
                                  (uint16_t)block[2 * i] +
                                  ((uint64_t)(uint16_t)block[2 * i + 1] << 16);
    }
    stress->accepted += (uint32_t)written;
    index += (uint32_t)count;
    if ((index & 0x1FF) == 0) {
      struct timespec pause = { 0, 50000 };
      nanosleep(&pause, NULL);
    }
  }
  atomic_store_explicit(&stress->accepted_final, stress->accepted, memory_order_release);
  atomic_store_explicit(&stress->done, 1, memory_order_release);
  return NULL;
}

static void *stress_consumer(void *argument)
{
  struct stress *stress = argument;
  int16_t block[64 * 2];
  uint64_t checksum = 0;
  uint32_t real = 0;
  uint32_t requested = 0;

  for (;;) {
    size_t got = audio_ring_read(&stress->ring, block, 64);
    for (size_t i = 0; i < got; i++) {
      checksum = checksum * 1000003u + (uint16_t)block[2 * i] +
                 ((uint64_t)(uint16_t)block[2 * i + 1] << 16);
    }
    real += (uint32_t)got;
    requested += 64;
    if (atomic_load_explicit(&stress->done, memory_order_acquire) &&
        real == atomic_load_explicit(&stress->accepted_final, memory_order_acquire))
      break;
    if (got == 0) sched_yield();
  }
  stress->consumer_checksum = checksum;
  stress->requested = requested;
  return (void *)(uintptr_t)real;
}

static int test_ring_threads(const char *name)
{
  int16_t storage[256 * 2];
  struct stress stress;
  pthread_t producer, consumer;
  void *real_pointer = NULL;

  memset(&stress, 0, sizeof stress);
  stress.total = 300000;
  REQUIRE(audio_ring_init(&stress.ring, storage, 256) != 0, "ring init");
  atomic_init(&stress.accepted_final, 0);
  atomic_init(&stress.done, 0);
  REQUIRE(pthread_create(&consumer, NULL, stress_consumer, &stress) == 0, "consumer thread");
  REQUIRE(pthread_create(&producer, NULL, stress_producer, &stress) == 0, "producer thread");
  pthread_join(producer, NULL);
  pthread_join(consumer, &real_pointer);

  uint32_t real = (uint32_t)(uintptr_t)real_pointer;
  REQUIRE(real == stress.accepted, "consumer did not read every accepted frame");
  REQUIRE((uint64_t)stress.accepted + audio_ring_dropped_frames(&stress.ring) ==
              (uint64_t)stress.total, "accepted plus dropped is not the input count");
  REQUIRE((uint64_t)real + audio_ring_underrun_frames(&stress.ring) ==
              (uint64_t)stress.requested, "underrun frame accounting");
  REQUIRE(stress.producer_checksum == stress.consumer_checksum, "checksum mismatch");
  printf("  stress: accepted %u dropped %llu underrun %llu frames (%llu events)\n",
         stress.accepted, (unsigned long long)audio_ring_dropped_frames(&stress.ring),
         (unsigned long long)audio_ring_underrun_frames(&stress.ring),
         (unsigned long long)audio_ring_underrun_events(&stress.ring));
  return 0;
}

static uint16_t read_u16(const uint8_t *data)
{
  return (uint16_t)(data[0] | (data[1] << 8));
}

static uint32_t read_u32(const uint8_t *data)
{
  return (uint32_t)data[0] | ((uint32_t)data[1] << 8) | ((uint32_t)data[2] << 16) |
         ((uint32_t)data[3] << 24);
}

static int test_wav(const char *name)
{
  const char *path = "/tmp/opencode/ristar_audio_test.wav";
  struct wav_writer writer;
  int16_t *frames = malloc(48000 * 2 * sizeof(int16_t));
  uint8_t header[44];
  FILE *file;
  long size;

  REQUIRE(frames != NULL, "allocation");
  for (size_t i = 0; i < 48000 * 2; i++) frames[i] = (int16_t)(i & 0x7FFF);
  REQUIRE(wav_open(&writer, path, 48000, 2) != 0, "wav open");
  REQUIRE(wav_write(&writer, frames, 48000) != 0, "wav write");
  REQUIRE(wav_close(&writer) != 0, "wav close");
  free(frames);

  file = fopen(path, "rb");
  REQUIRE(file != NULL, "wav reopen");
  REQUIRE(fread(header, 1, sizeof header, file) == sizeof header, "wav header read");
  fseek(file, 0, SEEK_END);
  size = ftell(file);
  fclose(file);
  remove(path);

  REQUIRE(memcmp(header, "RIFF", 4) == 0, "RIFF tag");
  REQUIRE(read_u32(header + 4) == 36 + 48000 * 4, "RIFF size");
  REQUIRE(memcmp(header + 8, "WAVE", 4) == 0, "WAVE tag");
  REQUIRE(memcmp(header + 12, "fmt ", 4) == 0, "fmt tag");
  REQUIRE(read_u32(header + 16) == 16, "fmt size");
  REQUIRE(read_u16(header + 20) == 1, "PCM format");
  REQUIRE(read_u16(header + 22) == 2, "channel count");
  REQUIRE(read_u32(header + 24) == 48000, "sample rate");
  REQUIRE(read_u32(header + 28) == 48000 * 4, "byte rate");
  REQUIRE(read_u16(header + 32) == 4, "block align");
  REQUIRE(read_u16(header + 34) == 16, "bits per sample");
  REQUIRE(memcmp(header + 36, "data", 4) == 0, "data tag");
  REQUIRE(read_u32(header + 40) == 48000 * 4, "data size");
  REQUIRE(size == 44 + 48000 * 4, "file size");
  return 0;
}

struct test_case {
  const char *name;
  int (*run)(const char *name);
};

int main(void)
{
  static const struct test_case tests[] = {
    { "psg-tone-period-1", test_period_one },
    { "psg-tone-period-16", test_period_16 },
    { "psg-tone-period-100", test_period_100 },
    { "psg-tone-period-254", test_period_254 },
    { "psg-tone-period-1000", test_period_1000 },
    { "psg-period-zero-as-one", test_period_zero },
    { "psg-volume-db", test_volume },
    { "psg-silence-at-15", test_silence },
    { "psg-write-ahead-keeps-samples", test_write_ahead },
    { "psg-noise-white-period", test_noise_white },
    { "psg-noise-periodic-period", test_noise_periodic },
    { "psg-latch-data-after-volume", test_latch },
    { "psg-deterministic", test_deterministic },
    { "resampler-gain-1k", test_gain_1k },
    { "resampler-gain-5k", test_gain_5k },
    { "resampler-gain-10k", test_gain_10k },
    { "resampler-gain-15k", test_gain_15k },
    { "resampler-gain-20k", test_gain_20k },
    { "resampler-alias-30k", test_alias_30k },
    { "resampler-alias-40k", test_alias_40k },
    { "fm-passband-gain", test_fm_gain },
    { "audio-length-one-second", test_length_one_second },
    { "audio-length-one-minute", test_length_one_minute },
    { "mixer-deterministic", test_mixer_deterministic },
    { "ring-overrun", test_ring_overrun },
    { "ring-underrun", test_ring_underrun },
    { "ring-two-thread-stress", test_ring_threads },
    { "wav-header", test_wav },
  };

  for (size_t i = 0; i < sizeof tests / sizeof tests[0]; i++) {
    cases_run++;
    if (tests[i].run(tests[i].name) == 0) {
      printf("ok %s\n", tests[i].name);
    } else {
      cases_failed++;
    }
  }
  if (cases_failed) {
    printf("FAIL: check-audio %u failed of %u\n", cases_failed, cases_run);
    return 1;
  }
  printf("PASS: check-audio cases=%u\n", cases_run);
  return 0;
}
