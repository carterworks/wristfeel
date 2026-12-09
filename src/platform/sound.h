#ifndef SOUND_H
#define SOUND_H

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

/* The sound subsystem: the Z80 running the translated driver, its bus (8 KiB
   RAM, bank latch, banked ROM window), the YM2612, the PSG and the 48 kHz
   mixer.  Every time is an absolute master-clock count whose origin is the
   start of frame 0 (docs/notes/sound_wiring.md 1). */

#define SOUND_FRAME_MCLK 896040
#define SOUND_OUTPUT_RATE 48000
#define SOUND_MAX_FRAME_OUTPUT 1024

enum sound_source { SOUND_M68K = 0, SOUND_Z80 = 1 };

struct sound_stats {
  uint64_t z80_tstates;
  uint64_t z80_banked_reads;
  uint64_t ym_writes[2];
  uint64_t psg_writes[2];
  uint64_t dac_writes;
  uint64_t output_frames;
  uint64_t dropped_samples;
  unsigned parks;
  unsigned image_loads;
};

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

/* Observation, for tests, logs and hashes. */
const uint8_t *sound_z80_ram(void);
uint64_t sound_output_hash(void);
void sound_get_stats(struct sound_stats *stats);
int sound_log_open(const char *path);
void sound_log_close(void);
int sound_wav_open(const char *path);
void sound_wav_close(void);

/* Tests observe every chip write through this hook. */
typedef void (*sound_write_hook)(int64_t time, int is_psg, unsigned port,
                                 uint8_t value, enum sound_source who);
void sound_set_write_hook(sound_write_hook hook);

#endif
