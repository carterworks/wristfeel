#include "audio.h"

#include <stdlib.h>
#include <string.h>

#define FILTER_ROWS (AUDIO_FILTER_PHASES + 1u)
#define PI_Q24 52707179

static const int16_t sine_quarter_q15[257] = {
  0, 201, 402, 603, 804, 1005, 1206, 1407, 1608, 1809, 2009, 2210,
  2410, 2611, 2811, 3012, 3212, 3412, 3612, 3811, 4011, 4210, 4410, 4609,
  4808, 5007, 5205, 5404, 5602, 5800, 5998, 6195, 6393, 6590, 6786, 6983,
  7179, 7375, 7571, 7767, 7962, 8157, 8351, 8545, 8739, 8933, 9126, 9319,
  9512, 9704, 9896, 10087, 10278, 10469, 10659, 10849, 11039, 11228, 11417, 11605,
  11793, 11980, 12167, 12353, 12539, 12725, 12910, 13094, 13279, 13462, 13645, 13828,
  14010, 14191, 14372, 14553, 14732, 14912, 15090, 15269, 15446, 15623, 15800, 15976,
  16151, 16325, 16499, 16673, 16846, 17018, 17189, 17360, 17530, 17700, 17869, 18037,
  18204, 18371, 18537, 18703, 18868, 19032, 19195, 19357, 19519, 19680, 19841, 20000,
  20159, 20317, 20475, 20631, 20787, 20942, 21096, 21250, 21403, 21554, 21705, 21856,
  22005, 22154, 22301, 22448, 22594, 22739, 22884, 23027, 23170, 23311, 23452, 23592,
  23731, 23870, 24007, 24143, 24279, 24413, 24547, 24680, 24811, 24942, 25072, 25201,
  25329, 25456, 25582, 25708, 25832, 25955, 26077, 26198, 26319, 26438, 26556, 26674,
  26790, 26905, 27019, 27133, 27245, 27356, 27466, 27575, 27683, 27790, 27896, 28001,
  28105, 28208, 28310, 28411, 28510, 28609, 28706, 28803, 28898, 28992, 29085, 29177,
  29268, 29358, 29447, 29534, 29621, 29706, 29791, 29874, 29956, 30037, 30117, 30195,
  30273, 30349, 30424, 30498, 30571, 30643, 30714, 30783, 30852, 30919, 30985, 31050,
  31113, 31176, 31237, 31297, 31356, 31414, 31470, 31526, 31580, 31633, 31685, 31736,
  31785, 31833, 31880, 31926, 31971, 32014, 32057, 32098, 32137, 32176, 32213, 32250,
  32285, 32318, 32351, 32382, 32412, 32441, 32469, 32495, 32521, 32545, 32567, 32589,
  32609, 32628, 32646, 32663, 32678, 32692, 32705, 32717, 32728, 32737, 32745, 32752,
  32757, 32761, 32765, 32766, 32767,
};

static int32_t sin_quarter_q15(uint32_t phase)
{
  if (phase >= (1u << 30)) return sine_quarter_q15[256];
  uint32_t index = phase >> 22;
  uint32_t fraction = (phase >> 14) & 0xFF;
  int32_t a = sine_quarter_q15[index];
  int32_t b = sine_quarter_q15[index + 1];

  return a + (int32_t)(((int64_t)(b - a) * (int32_t)fraction) >> 8);
}

static int32_t sin_full_q15(uint32_t phase)
{
  unsigned quadrant = phase >> 30;
  uint32_t quarter = phase & 0x3FFFFFFFu;

  switch (quadrant) {
    case 0: return sin_quarter_q15(quarter);
    case 1: return sin_quarter_q15((1u << 30) - quarter);
    case 2: return -sin_quarter_q15(quarter);
    default: return -sin_quarter_q15((1u << 30) - quarter);
  }
}

static int32_t sinc_from_z_q24(int64_t z_q24)
{
  if (z_q24 == 0) return 1 << 24;
  int64_t sin_q24 = (int64_t)sin_full_q15((uint32_t)((uint64_t)z_q24 << 7)) * 512;
  int64_t denominator_q24 = (PI_Q24 * z_q24) >> 24;

  if (denominator_q24 == 0) return 1 << 24;
  return (int32_t)((sin_q24 * (1LL << 24)) / denominator_q24);
}

static int audio_filter_init(struct audio_filter *filter, uint32_t fc_num, uint32_t fc_den,
                             unsigned taps)
{
  unsigned d;
  uint32_t fc_q24;
  uint32_t two_fc_q24;

  if (fc_den == 0 || taps < 3 || (taps & 1u) == 0) return 0;
  filter->coeff = calloc((size_t)FILTER_ROWS * taps, sizeof(int32_t));
  if (!filter->coeff) return 0;
  filter->taps = taps;
  d = (taps - 1) / 2;
  fc_q24 = (uint32_t)(((uint64_t)fc_num << 24) / fc_den);
  two_fc_q24 = fc_q24 * 2;

  for (unsigned phase = 0; phase < FILTER_ROWS; phase++) {
    int32_t *row = filter->coeff + (size_t)phase * taps;
    uint32_t fraction_q16 = phase << 8;
    int64_t sum = 0;

    for (unsigned tap = 0; tap < taps; tap++) {
      int64_t u_q16 = (int64_t)fraction_q16 +
                      ((int64_t)(taps - 1 - tap) - (int64_t)d) * 65536;
      uint64_t magnitude = (uint64_t)(u_q16 < 0 ? -u_q16 : u_q16);

      if (magnitude >= (uint64_t)d * 65536u) continue;
      uint32_t x_q16 = (uint32_t)(magnitude / d);
      int64_t z_q24 = ((int64_t)two_fc_q24 * (int64_t)magnitude) >> 16;
      int32_t sinc_q24 = sinc_from_z_q24(z_q24);
      int64_t z1_q24 = ((int64_t)x_q16 << 8) + (1 << 23);
      int64_t z2_q24 = ((int64_t)x_q16 << 9) + (1 << 23);
      int32_t cos1_q15 = sin_full_q15((uint32_t)((uint64_t)z1_q24 << 7));
      int32_t cos2_q15 = sin_full_q15((uint32_t)((uint64_t)z2_q24 << 7));
      int64_t window_q15 = 13763 + (16384LL * cos1_q15) / 32768 +
                           (2621LL * cos2_q15) / 32768;
      int64_t kernel_q24;

      if (window_q15 < 0) window_q15 = 0;
      kernel_q24 = (((int64_t)sinc_q24 * two_fc_q24) / (1LL << 24) * window_q15) /
                  32768;
      row[tap] = (int32_t)(kernel_q24 * 64);
      sum += row[tap];
    }

    if (sum != 0) {
      int64_t total = 0;
      for (unsigned tap = 0; tap < taps; tap++)
        row[tap] = (int32_t)(((int64_t)row[tap] * (1LL << 30)) / sum);
      for (unsigned tap = 0; tap < taps; tap++) total += row[tap];
      row[d] = (int32_t)((int64_t)row[d] + ((1LL << 30) - total));
    }
  }
  return 1;
}

static void audio_filter_destroy(struct audio_filter *filter)
{
  free(filter->coeff);
  filter->coeff = NULL;
  filter->taps = 0;
}

static int audio_resampler_init(struct audio_resampler *resampler,
                                const struct audio_filter *filter, uint32_t in_period_mclk,
                                size_t capacity)
{
  if (capacity == 0 || (capacity & (capacity - 1)) != 0) return 0;
  resampler->history = calloc(capacity, sizeof(int16_t));
  if (!resampler->history) return 0;
  resampler->filter = filter;
  resampler->in_period_mclk = in_period_mclk;
  resampler->mask = (uint32_t)(capacity - 1);
  resampler->in_count = 0;
  return 1;
}

static void audio_resampler_reset(struct audio_resampler *resampler)
{
  memset(resampler->history, 0, ((size_t)resampler->mask + 1) * sizeof(int16_t));
  resampler->in_count = 0;
}

static void audio_resampler_push(struct audio_resampler *resampler, const int16_t *samples,
                                 size_t count)
{
  for (size_t i = 0; i < count; i++) {
    resampler->history[resampler->in_count & resampler->mask] = samples[i];
    resampler->in_count++;
  }
}

static int32_t audio_resampler_sample(const struct audio_resampler *resampler,
                                      uint64_t output_index)
{
  const struct audio_filter *filter = resampler->filter;
  const uint64_t subclocks = 16;
  uint64_t time = output_index * AUDIO_MASTER_CLOCK * subclocks / AUDIO_OUTPUT_RATE;
  uint64_t period = (uint64_t)resampler->in_period_mclk * subclocks;
  uint64_t position = time / period;
  uint32_t fraction = (uint32_t)(time % period);
  uint32_t scaled = fraction * AUDIO_FILTER_PHASES;
  uint32_t phase = scaled / (uint32_t)period;
  uint32_t weight = (uint32_t)(((uint64_t)(scaled % period) * 1024u) / period);
  const int32_t *row0 = filter->coeff + (size_t)phase * filter->taps;
  const int32_t *row1 = row0 + filter->taps;
  int64_t base = (int64_t)position - (int64_t)(filter->taps - 1);
  int64_t acc = 0;

  for (unsigned tap = 0; tap < filter->taps; tap++) {
    int64_t index = base + (int64_t)tap;
    int32_t sample = 0;

    if (index >= 0 && (uint64_t)index < resampler->in_count &&
        (uint64_t)index + (uint64_t)resampler->mask + 1 >= resampler->in_count)
      sample = resampler->history[(uint64_t)index & resampler->mask];

    int64_t coefficient = ((int64_t)row0[tap] * (int64_t)(1024u - weight) +
                           (int64_t)row1[tap] * (int64_t)weight) / 1024;
    acc += (int64_t)sample * coefficient;
  }

  return (int32_t)((acc + (1LL << 29)) / (1LL << 30));
}

int audio_mixer_init(struct audio_mixer *mixer)
{
  memset(mixer, 0, sizeof *mixer);
  mixer->psg_gain_q15 = 16384;
  mixer->fm_gain_q15 = 16384;

  if (!audio_filter_init(&mixer->psg_filter, 22000u * AUDIO_PSG_PERIOD_MCLK,
                         AUDIO_MASTER_CLOCK, AUDIO_PSG_TAPS))
    goto fail;
  if (!audio_filter_init(&mixer->fm_filter, 22000u * AUDIO_FM_PERIOD_MCLK,
                         AUDIO_MASTER_CLOCK, AUDIO_FM_TAPS))
    goto fail;
  if (!audio_resampler_init(&mixer->psg, &mixer->psg_filter, AUDIO_PSG_PERIOD_MCLK,
                            AUDIO_PSG_HISTORY))
    goto fail;
  if (!audio_resampler_init(&mixer->fm_l, &mixer->fm_filter, AUDIO_FM_PERIOD_MCLK,
                            AUDIO_FM_HISTORY))
    goto fail;
  if (!audio_resampler_init(&mixer->fm_r, &mixer->fm_filter, AUDIO_FM_PERIOD_MCLK,
                            AUDIO_FM_HISTORY))
    goto fail;
  return 1;

fail:
  audio_mixer_destroy(mixer);
  return 0;
}

void audio_mixer_destroy(struct audio_mixer *mixer)
{
  free(mixer->psg.history);
  free(mixer->fm_l.history);
  free(mixer->fm_r.history);
  audio_filter_destroy(&mixer->psg_filter);
  audio_filter_destroy(&mixer->fm_filter);
  memset(mixer, 0, sizeof *mixer);
}

void audio_mixer_reset(struct audio_mixer *mixer)
{
  audio_resampler_reset(&mixer->psg);
  audio_resampler_reset(&mixer->fm_l);
  audio_resampler_reset(&mixer->fm_r);
  mixer->total_mclk = 0;
  mixer->out_count = 0;
}

void audio_mixer_set_gain(struct audio_mixer *mixer, int32_t psg_gain_q15,
                          int32_t fm_gain_q15)
{
  mixer->psg_gain_q15 = psg_gain_q15;
  mixer->fm_gain_q15 = fm_gain_q15;
}

void audio_mixer_push_fm(struct audio_mixer *mixer, const int16_t *stereo, size_t frames)
{
  for (size_t i = 0; i < frames; i++) {
    int16_t left = stereo[2 * i];
    int16_t right = stereo[2 * i + 1];

    audio_resampler_push(&mixer->fm_l, &left, 1);
    audio_resampler_push(&mixer->fm_r, &right, 1);
  }
}

void audio_mixer_push_psg(struct audio_mixer *mixer, const int16_t *mono, size_t samples)
{
  audio_resampler_push(&mixer->psg, mono, samples);
}

size_t audio_output_samples_for_mclk(uint64_t master_clock_time)
{
  uint64_t samples = (master_clock_time * AUDIO_OUTPUT_RATE + AUDIO_MASTER_CLOCK - 1) /
                     AUDIO_MASTER_CLOCK;

  return (size_t)samples;
}

size_t audio_mixer_pending(const struct audio_mixer *mixer)
{
  size_t target = audio_output_samples_for_mclk(mixer->total_mclk);

  if ((uint64_t)target <= mixer->out_count) return 0;
  return target - (size_t)mixer->out_count;
}

size_t audio_mixer_render(struct audio_mixer *mixer, uint64_t elapsed_mclk, int16_t *stereo_out,
                          size_t capacity_frames)
{
  size_t produced = 0;
  size_t target;

  mixer->total_mclk += elapsed_mclk;
  target = audio_output_samples_for_mclk(mixer->total_mclk);

  while ((uint64_t)target > mixer->out_count && produced < capacity_frames) {
    int32_t psg = audio_resampler_sample(&mixer->psg, mixer->out_count);
    int32_t left = audio_resampler_sample(&mixer->fm_l, mixer->out_count);
    int32_t right = audio_resampler_sample(&mixer->fm_r, mixer->out_count);
    int64_t mixed_left = ((int64_t)psg * mixer->psg_gain_q15 +
                          (int64_t)left * mixer->fm_gain_q15) / 32768;
    int64_t mixed_right = ((int64_t)psg * mixer->psg_gain_q15 +
                           (int64_t)right * mixer->fm_gain_q15) / 32768;

    if (mixed_left > 32767) mixed_left = 32767;
    if (mixed_left < -32768) mixed_left = -32768;
    if (mixed_right > 32767) mixed_right = 32767;
    if (mixed_right < -32768) mixed_right = -32768;
    stereo_out[2 * produced] = (int16_t)mixed_left;
    stereo_out[2 * produced + 1] = (int16_t)mixed_right;
    produced++;
    mixer->out_count++;
  }
  return produced;
}

uint64_t audio_mixer_output_count(const struct audio_mixer *mixer)
{
  return mixer->out_count;
}

int audio_ring_init(struct audio_ring *ring, int16_t *storage, size_t capacity_frames)
{
  if (!storage || capacity_frames == 0 || (capacity_frames & (capacity_frames - 1)) != 0)
    return 0;
  memset(ring, 0, sizeof *ring);
  memset(storage, 0, capacity_frames * 2 * sizeof(int16_t));
  ring->frames = storage;
  ring->capacity = capacity_frames;
  atomic_init(&ring->head, 0);
  atomic_init(&ring->tail, 0);
  atomic_init(&ring->dropped_frames, 0);
  atomic_init(&ring->underrun_frames, 0);
  atomic_init(&ring->underrun_events, 0);
  return 1;
}

void audio_ring_reset(struct audio_ring *ring)
{
  atomic_store_explicit(&ring->head, 0, memory_order_relaxed);
  atomic_store_explicit(&ring->tail, 0, memory_order_relaxed);
  atomic_store_explicit(&ring->dropped_frames, 0, memory_order_relaxed);
  atomic_store_explicit(&ring->underrun_frames, 0, memory_order_relaxed);
  atomic_store_explicit(&ring->underrun_events, 0, memory_order_relaxed);
  ring->last_l = 0;
  ring->last_r = 0;
}

size_t audio_ring_write(struct audio_ring *ring, const int16_t *stereo, size_t frames)
{
  size_t mask = ring->capacity - 1;
  size_t head = atomic_load_explicit(&ring->head, memory_order_relaxed);
  size_t tail = atomic_load_explicit(&ring->tail, memory_order_acquire);
  size_t used = head - tail;
  size_t space = ring->capacity - used;
  size_t count = frames < space ? frames : space;

  for (size_t i = 0; i < count; i++) {
    size_t slot = (head + i) & mask;
    ring->frames[2 * slot] = stereo[2 * i];
    ring->frames[2 * slot + 1] = stereo[2 * i + 1];
  }
  atomic_store_explicit(&ring->head, head + count, memory_order_release);
  if (count < frames)
    atomic_fetch_add_explicit(&ring->dropped_frames, (uint64_t)(frames - count),
                              memory_order_relaxed);
  return count;
}

size_t audio_ring_read(struct audio_ring *ring, int16_t *stereo, size_t frames)
{
  size_t mask = ring->capacity - 1;
  size_t tail = atomic_load_explicit(&ring->tail, memory_order_relaxed);
  size_t head = atomic_load_explicit(&ring->head, memory_order_acquire);
  size_t available = head - tail;
  size_t count = frames < available ? frames : available;

  for (size_t i = 0; i < count; i++) {
    size_t slot = (tail + i) & mask;
    stereo[2 * i] = ring->frames[2 * slot];
    stereo[2 * i + 1] = ring->frames[2 * slot + 1];
  }
  if (count > 0) {
    ring->last_l = stereo[2 * (count - 1)];
    ring->last_r = stereo[2 * (count - 1) + 1];
  }
  atomic_store_explicit(&ring->tail, tail + count, memory_order_release);

  if (count < frames) {
    int32_t left = ring->last_l;
    int32_t right = ring->last_r;

    atomic_fetch_add_explicit(&ring->underrun_events, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&ring->underrun_frames, (uint64_t)(frames - count),
                              memory_order_relaxed);
    for (size_t i = count; i < frames; i++) {
      stereo[2 * i] = (int16_t)left;
      stereo[2 * i + 1] = (int16_t)right;
      left = left * 255 / 256;
      right = right * 255 / 256;
    }
    ring->last_l = (int16_t)left;
    ring->last_r = (int16_t)right;
  }
  return count;
}

size_t audio_ring_fill(const struct audio_ring *ring)
{
  size_t head = atomic_load_explicit(&ring->head, memory_order_acquire);
  size_t tail = atomic_load_explicit(&ring->tail, memory_order_acquire);

  return head - tail;
}

size_t audio_ring_space(const struct audio_ring *ring)
{
  return ring->capacity - audio_ring_fill(ring);
}

uint64_t audio_ring_dropped_frames(const struct audio_ring *ring)
{
  return atomic_load_explicit(&ring->dropped_frames, memory_order_relaxed);
}

uint64_t audio_ring_underrun_frames(const struct audio_ring *ring)
{
  return atomic_load_explicit(&ring->underrun_frames, memory_order_relaxed);
}

uint64_t audio_ring_underrun_events(const struct audio_ring *ring)
{
  return atomic_load_explicit(&ring->underrun_events, memory_order_relaxed);
}

static void put_u16le(uint8_t *out, uint32_t value)
{
  out[0] = (uint8_t)(value & 0xFF);
  out[1] = (uint8_t)((value >> 8) & 0xFF);
}

static void put_u32le(uint8_t *out, uint32_t value)
{
  out[0] = (uint8_t)(value & 0xFF);
  out[1] = (uint8_t)((value >> 8) & 0xFF);
  out[2] = (uint8_t)((value >> 16) & 0xFF);
  out[3] = (uint8_t)((value >> 24) & 0xFF);
}

static int wav_write_header(struct wav_writer *writer)
{
  uint8_t header[44];

  memset(header, 0, sizeof header);
  memcpy(header, "RIFF", 4);
  put_u32le(header + 4, 36);
  memcpy(header + 8, "WAVE", 4);
  memcpy(header + 12, "fmt ", 4);
  put_u32le(header + 16, 16);
  put_u16le(header + 20, 1);
  put_u16le(header + 22, writer->channels);
  put_u32le(header + 24, writer->sample_rate);
  put_u32le(header + 28, writer->sample_rate * writer->channels * 2);
  put_u16le(header + 32, writer->channels * 2);
  put_u16le(header + 34, 16);
  memcpy(header + 36, "data", 4);
  put_u32le(header + 40, 0);
  if (fwrite(header, 1, sizeof header, writer->file) != sizeof header) {
    writer->failed = 1;
    return 0;
  }
  return 1;
}

int wav_open(struct wav_writer *writer, const char *path, unsigned sample_rate,
             unsigned channels)
{
  memset(writer, 0, sizeof *writer);
  if (!path || sample_rate == 0 || channels == 0) return 0;
  writer->file = fopen(path, "wb");
  if (!writer->file) return 0;
  writer->sample_rate = sample_rate;
  writer->channels = channels;
  if (!wav_write_header(writer)) {
    fclose(writer->file);
    writer->file = NULL;
    return 0;
  }
  return 1;
}

int wav_write(struct wav_writer *writer, const int16_t *stereo, size_t frames)
{
  size_t samples;
  size_t bytes;

  if (!writer->file || writer->failed) return 0;
  samples = frames * writer->channels;
  bytes = samples * sizeof(int16_t);
  if (writer->data_bytes + bytes > 0xFFFFFFFFu) {
    writer->failed = 1;
    return 0;
  }
  if (fwrite(stereo, sizeof(int16_t), samples, writer->file) != samples) {
    writer->failed = 1;
    return 0;
  }
  writer->data_bytes += bytes;
  return 1;
}

int wav_close(struct wav_writer *writer)
{
  uint8_t field[4];

  if (!writer->file) return 0;
  if (!writer->failed) {
    uint32_t data = (uint32_t)writer->data_bytes;

    put_u32le(field, data + 36);
    if (fseek(writer->file, 4, SEEK_SET) != 0) writer->failed = 1;
    else if (fwrite(field, 1, 4, writer->file) != 4) writer->failed = 1;
    put_u32le(field, data);
    if (!writer->failed && fseek(writer->file, 40, SEEK_SET) != 0) writer->failed = 1;
    else if (!writer->failed && fwrite(field, 1, 4, writer->file) != 4)
      writer->failed = 1;
  }
  if (fclose(writer->file) != 0) writer->failed = 1;
  writer->file = NULL;
  return !writer->failed;
}
