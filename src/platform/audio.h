#ifndef AUDIO_H
#define AUDIO_H

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

#define AUDIO_MASTER_CLOCK 53693175u
#define AUDIO_OUTPUT_RATE 48000u
#define AUDIO_FM_PERIOD_MCLK 1008u
#define AUDIO_PSG_PERIOD_MCLK 240u
#define AUDIO_FILTER_PHASES 256u
#define AUDIO_PSG_TAPS 351u
#define AUDIO_FM_TAPS 87u
#define AUDIO_PSG_HISTORY 8192u
#define AUDIO_FM_HISTORY 2048u

struct audio_filter {
  int32_t *coeff;
  unsigned taps;
};

struct audio_resampler {
  const struct audio_filter *filter;
  uint32_t in_period_mclk;
  int16_t *history;
  uint32_t mask;
  uint64_t in_count;
};

struct audio_mixer {
  struct audio_filter psg_filter;
  struct audio_filter fm_filter;
  struct audio_resampler psg;
  struct audio_resampler fm_l;
  struct audio_resampler fm_r;
  int32_t psg_gain_q15;
  int32_t fm_gain_q15;
  uint64_t total_mclk;
  uint64_t out_count;
};

int audio_mixer_init(struct audio_mixer *mixer);
void audio_mixer_destroy(struct audio_mixer *mixer);
void audio_mixer_reset(struct audio_mixer *mixer);
void audio_mixer_set_gain(struct audio_mixer *mixer, int32_t psg_gain_q15,
                          int32_t fm_gain_q15);
void audio_mixer_push_fm(struct audio_mixer *mixer, const int16_t *stereo, size_t frames);
void audio_mixer_push_psg(struct audio_mixer *mixer, const int16_t *mono, size_t samples);
size_t audio_mixer_render(struct audio_mixer *mixer, uint64_t elapsed_mclk,
                          int16_t *stereo_out, size_t capacity_frames);

size_t audio_output_samples_for_mclk(uint64_t master_clock_time);

struct wav_writer {
  FILE *file;
  uint32_t sample_rate;
  uint32_t channels;
  uint64_t data_bytes;
  int failed;
};

int wav_open(struct wav_writer *writer, const char *path, unsigned sample_rate,
             unsigned channels);
int wav_write(struct wav_writer *writer, const int16_t *stereo, size_t frames);
int wav_close(struct wav_writer *writer);

#endif
