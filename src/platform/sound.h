#ifndef SOUND_H
#define SOUND_H

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

#define SOUND_FRAME_MCLK 896040
#define SOUND_OUTPUT_RATE 48000
#define SOUND_MAX_FRAME_OUTPUT 1024

/* rom must stay valid for the lifetime of the subsystem. */
int sound_init(const uint8_t *rom, uint32_t rom_size);
void sound_shutdown(void);
void sound_reset(void);

/* 68000 side of the Z80 bus.  sound_m68k_read/write take a Z80-space address
   0x0000-0x7FFF and are only called while sound_bus_granted() is true. */
void sound_bus_request(int requested, int64_t now);
void sound_reset_line(int released, int64_t now);
int sound_bus_granted(void);
uint8_t sound_m68k_read(uint16_t zaddr, int64_t now);
void sound_m68k_write(uint16_t zaddr, uint8_t value, int64_t now);
void sound_psg_write(uint8_t value, int64_t now);

/* Runs everything to `end` (the next frame boundary) and returns the 48 kHz
   stereo frames for the time since the previous call. */
size_t sound_frame_end(int64_t end, int16_t *stereo_out, size_t capacity);

int sound_wav_open(const char *path);
void sound_wav_close(void);

#endif
