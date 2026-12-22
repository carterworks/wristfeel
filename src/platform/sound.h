#ifndef SOUND_H
#define SOUND_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define SOUND_MAX_FRAME_OUTPUT 1024

/* Runs everything to `end`, the next frame boundary, and returns how many 48 kHz
   stereo frames were made since the last one. */
size_t sound_frame_end(int64_t end, int16_t (*stereo_out)[2], size_t capacity);

bool sound_wav_open(const char *path);
void sound_wav_close(void);

#endif
