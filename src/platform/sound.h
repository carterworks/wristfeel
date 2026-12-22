#ifndef SOUND_H
#define SOUND_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define SOUND_MAX_FRAME_OUTPUT 1024

void sound_reset(void);

/* The 68000 reaches the Z80's addresses 0x0000-0x7FFF only while sound_bus_granted(). */
void sound_bus_request(bool requested, int64_t now);
void sound_reset_line(bool released, int64_t now);
bool sound_bus_granted(void);
uint8_t sound_m68k_read(uint16_t zaddr, int64_t now);
void sound_m68k_write(uint16_t zaddr, uint8_t value, int64_t now);
void sound_psg_write(uint8_t value, int64_t now);

/* Runs everything to `end`, the next frame boundary, and returns how many 48 kHz
   stereo frames were made since the last one. */
size_t sound_frame_end(int64_t end, int16_t (*stereo_out)[2], size_t capacity);

bool sound_wav_open(const char *path);
void sound_wav_close(void);

#endif
