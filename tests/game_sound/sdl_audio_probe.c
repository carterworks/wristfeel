#include "platform.h"

#include <SDL.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/* Linked into the real SDL game with --wrap: records what run.c hands the
   back end, what the back end queues, and the queue left after each paced
   frame, then prints the measurements when the game exits. */

enum {
  MAX_FRAMES = 1 << 16,
  BYTES_PER_FRAME = 4,
  DROP_CAP_FRAMES = 48000 / 4,
  DEVICE_BUFFER_FRAMES = 1024,
  FRAMES_PER_MINUTE = 3600,
};

#define MASTER_CLOCK_HZ 53693175.0
#define GAME_FRAME_MCLK 896040.0
#define FRAME_BUDGET_MS (1000.0 * GAME_FRAME_MCLK / MASTER_CLOCK_HZ)

int __real_SDL_QueueAudio(SDL_AudioDeviceID dev, const void *data, Uint32 len);
void __real_plat_audio_submit(const int16_t *stereo_samples, int frame_count);
void __real_plat_pace_frame(void);

static SDL_AudioDeviceID device;
static unsigned frames;
static int submitted[MAX_FRAMES];
static uint64_t queued_by_backend[MAX_FRAMES];
static uint32_t queue_after_pace[MAX_FRAMES];
static float work_ms[MAX_FRAMES];
static float interval_ms[MAX_FRAMES];
static uint64_t start_ticks;
static uint64_t last_paced;
static int registered;

static void report(void);

int __wrap_SDL_QueueAudio(SDL_AudioDeviceID dev, const void *data, Uint32 len)
{
  device = dev;
  if (frames < MAX_FRAMES) queued_by_backend[frames] += len / BYTES_PER_FRAME;
  return __real_SDL_QueueAudio(dev, data, len);
}

void __wrap_plat_audio_submit(const int16_t *stereo_samples, int frame_count)
{
  if (!registered) {
    registered = 1;
    start_ticks = SDL_GetPerformanceCounter();
    atexit(report);
  }
  if (frames < MAX_FRAMES) submitted[frames] = frame_count;
  __real_plat_audio_submit(stereo_samples, frame_count);
}

/* RISTAR_PROBE_FRAME_WORK_US stands in for a host too slow to keep up: every
   frame spends that long before pacing. */
static void simulate_slow_host(void)
{
  static long work_us = -1;
  uint64_t until;

  if (work_us < 0) {
    const char *value = getenv("RISTAR_PROBE_FRAME_WORK_US");
    work_us = value ? strtol(value, NULL, 10) : 0;
  }
  if (work_us <= 0) return;
  until = SDL_GetPerformanceCounter() + (uint64_t)work_us * SDL_GetPerformanceFrequency() / 1000000;
  while (SDL_GetPerformanceCounter() < until) SDL_Delay(1);
}

static double ms_between(uint64_t from, uint64_t to)
{
  return 1000.0 * (double)(to - from) / (double)SDL_GetPerformanceFrequency();
}

/* A frame's work is the time from the end of the previous paced wait to the
   start of this one: the game, the sound and the presentation, no waiting. */
void __wrap_plat_pace_frame(void)
{
  uint64_t work_done, paced;

  simulate_slow_host();
  work_done = SDL_GetPerformanceCounter();
  __real_plat_pace_frame();
  paced = SDL_GetPerformanceCounter();
  if (frames < MAX_FRAMES) {
    queue_after_pace[frames] =
        device ? SDL_GetQueuedAudioSize(device) / BYTES_PER_FRAME : 0;
    if (last_paced) {
      work_ms[frames] = (float)ms_between(last_paced, work_done);
      interval_ms[frames] = (float)ms_between(last_paced, paced);
    }
    frames++;
  }
  last_paced = paced;
}

struct span_stats {
  uint32_t queue_min, queue_max;
  double queue_mean;
  unsigned below_one_buffer, refills;
  double interval_mean, interval_worst, work_mean, work_worst;
  unsigned over_budget;
};

static struct span_stats span(unsigned from, unsigned to)
{
  struct span_stats st = { .queue_min = UINT32_MAX };
  double queue_sum = 0, interval_sum = 0, work_sum = 0;
  unsigned n = 0;

  for (unsigned i = from; i < to; i++) {
    uint32_t q = queue_after_pace[i];
    if (q < st.queue_min) st.queue_min = q;
    if (q > st.queue_max) st.queue_max = q;
    queue_sum += q;
    if (q < DEVICE_BUFFER_FRAMES) st.below_one_buffer++;
    if (i > 0 && queued_by_backend[i] > (uint64_t)submitted[i]) st.refills++;
    if (i == 0) continue;
    interval_sum += interval_ms[i];
    work_sum += work_ms[i];
    if (interval_ms[i] > st.interval_worst) st.interval_worst = interval_ms[i];
    if (work_ms[i] > st.work_worst) st.work_worst = work_ms[i];
    if (work_ms[i] > FRAME_BUDGET_MS) st.over_budget++;
    n++;
  }
  if (to > from) st.queue_mean = queue_sum / (to - from);
  else st.queue_min = 0;
  if (n) {
    st.interval_mean = interval_sum / n;
    st.work_mean = work_sum / n;
  }
  return st;
}

static int compare_float(const void *a, const void *b)
{
  float x = *(const float *)a, y = *(const float *)b;
  return (x > y) - (x < y);
}

static double work_percentile(unsigned from, unsigned to, double p)
{
  static float sorted[MAX_FRAMES];
  unsigned n = 0;

  for (unsigned i = from; i < to; i++)
    if (i > 0) sorted[n++] = work_ms[i];
  if (!n) return 0;
  qsort(sorted, n, sizeof *sorted, compare_float);
  return sorted[(unsigned)(p * (n - 1))];
}

static void report_pacing(unsigned warmup)
{
  struct span_stats all;

  for (unsigned m = 0; frames >= 2 * FRAMES_PER_MINUTE && m * FRAMES_PER_MINUTE < frames; m++) {
    unsigned from = m * FRAMES_PER_MINUTE, to = from + FRAMES_PER_MINUTE;
    struct span_stats st;
    if (to > frames) to = frames;
    if (from < warmup) from = warmup;
    st = span(from, to);
    printf("sdl-audio minute=%u frames=%u queue_min=%u queue_max=%u queue_mean=%.0f "
           "below_one_buffer=%u refills=%u interval_mean_ms=%.3f interval_worst_ms=%.3f "
           "work_mean_ms=%.3f work_worst_ms=%.3f over_budget=%u\n",
           m + 1, to - from, st.queue_min, st.queue_max, st.queue_mean, st.below_one_buffer,
           st.refills, st.interval_mean, st.interval_worst, st.work_mean, st.work_worst,
           st.over_budget);
  }
  all = span(warmup, frames);
  printf("sdl-audio pacing frames=%u interval_mean_ms=%.3f interval_worst_ms=%.3f "
         "work_mean_ms=%.3f work_p99_ms=%.3f work_worst_ms=%.3f over_budget=%u "
         "budget_ms=%.3f headroom_mean=%.1f%%\n",
         frames - warmup, all.interval_mean, all.interval_worst, all.work_mean,
         work_percentile(warmup, frames, 0.99), all.work_worst, all.over_budget, FRAME_BUDGET_MS,
         100.0 * (1.0 - all.work_mean / FRAME_BUDGET_MS));
}

static double mean_queue(unsigned from, unsigned to)
{
  double sum = 0;
  for (unsigned i = from; i < to; i++) sum += queue_after_pace[i];
  return to > from ? sum / (to - from) : 0;
}

static void report(void)
{
  double seconds = (double)(SDL_GetPerformanceCounter() - start_ticks) / SDL_GetPerformanceFrequency();
  unsigned warmup = frames < 120 ? frames : 60;
  unsigned window = frames > warmup + 1200 ? 600 : (frames - warmup) / 2;
  unsigned bad_sizes = 0, starved = 0, dropped = 0;
  uint64_t total = 0, expected;
  uint32_t lowest = UINT32_MAX, highest = 0;
  unsigned lowest_at = 0;
  unsigned extra_frames = 0;

  for (unsigned i = 0; i < frames; i++) {
    total += (uint64_t)submitted[i];
    if (submitted[i] != 801 && submitted[i] != 802) bad_sizes++;
    if (queued_by_backend[i] < (uint64_t)submitted[i]) dropped++;
    if (queued_by_backend[i] > (uint64_t)submitted[i]) extra_frames += (unsigned)(queued_by_backend[i] - (uint64_t)submitted[i]);
    if (i < warmup) continue;
    if (queue_after_pace[i] < DEVICE_BUFFER_FRAMES) starved++;
    if (queue_after_pace[i] < lowest) {
      lowest = queue_after_pace[i];
      lowest_at = i;
    }
    if (queue_after_pace[i] > highest) highest = queue_after_pace[i];
  }
  /* A refill is the back end's fault unless the host kept the game from running
     longer than the queue lasted: no queue survives a stall longer than itself. */
  unsigned refills_after_start = 0, host_stall_refills = 0;
  for (unsigned i = 1; i < frames; i++) {
    if (queued_by_backend[i] <= (uint64_t)submitted[i]) continue;
    refills_after_start++;
    if (work_ms[i] > queue_after_pace[i - 1] * 1000.0 / 48000.0) host_stall_refills++;
  }
  for (unsigned i = 0, shown = 0; i < frames && shown < 4; i++) {
    if (queued_by_backend[i] <= (uint64_t)submitted[i]) continue;
    printf("sdl-audio silence frame=%u added=%llu queue_before=%u queue_before_ms=%.3f "
           "work_ms=%.3f\n",
           i, (unsigned long long)(queued_by_backend[i] - (uint64_t)submitted[i]),
           i ? queue_after_pace[i - 1] : 0, i ? queue_after_pace[i - 1] * 1000.0 / 48000.0 : 0.0,
           work_ms[i]);
    shown++;
  }
  expected = (uint64_t)ceil(frames * GAME_FRAME_MCLK * 48000.0 / MASTER_CLOCK_HZ);
  printf("sdl-audio frames=%u seconds=%.3f host_hz=%.4f submitted=%llu expected=%llu "
         "bad_sizes=%u dropped_frames=%u silence_added=%u refills_after_start=%u "
         "host_stall_refills=%u\n",
         frames, seconds, frames / seconds, (unsigned long long)total, (unsigned long long)expected,
         bad_sizes, dropped, extra_frames, refills_after_start, host_stall_refills);
  printf("sdl-audio queue after warm-up of %u frames: min=%u at_frame=%u max=%u below_one_buffer=%u "
         "first_%us_mean=%.0f last_%us_mean=%.0f growth=%.0f cap=%u\n",
         warmup, frames > warmup ? lowest : 0, lowest_at, highest, starved, window / 60,
         mean_queue(warmup, warmup + window), window / 60,
         mean_queue(frames - window, frames),
         mean_queue(frames - window, frames) - mean_queue(warmup, warmup + window),
         (unsigned)DROP_CAP_FRAMES);
  report_pacing(warmup);
  fflush(stdout);
}
