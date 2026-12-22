#ifndef AUDIO_H
#define AUDIO_H

#include <stddef.h>
#include <stdint.h>

#define AUDIO_MASTER_CLOCK 53693175u
#define AUDIO_OUTPUT_RATE 48000u

void mixer_reset(void);
void mixer_push_fm(const int16_t (*stereo)[2], size_t frames);
void mixer_push_psg(const int16_t *mono, size_t samples);
size_t mixer_render(uint64_t elapsed_mclk, int16_t *stereo_out, size_t capacity_frames);

int wav_open(const char *path);
void wav_write(const int16_t *stereo, size_t frames);
void wav_close(void);

#endif
