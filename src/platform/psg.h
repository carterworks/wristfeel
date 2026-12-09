#ifndef PSG_H
#define PSG_H

#include <stddef.h>
#include <stdint.h>

#define PSG_MASTER_CLOCK 53693175u
#define PSG_CLOCK_DIVIDER 15u
#define PSG_MCYCLE_MCLK 240u
#define PSG_NATIVE_RATE_NUM PSG_MASTER_CLOCK
#define PSG_NATIVE_RATE_DEN PSG_MCYCLE_MCLK

/* A write first synthesises every sample before its time; those samples wait
   here for psg_run_until.  A frame is 3734 samples, so a caller that drains
   once per frame never fills the ring; if one does, the oldest samples are
   discarded and counted in dropped_samples, while the chip state stays exact. */
#define PSG_PENDING_SAMPLES 8192u

struct psg_channel {
  uint16_t period;
  uint16_t reload;
  uint16_t counter;
  uint8_t attenuation;
  uint8_t output;
};

struct psg_noise {
  uint16_t shift;
  uint16_t period;
  uint16_t counter;
  uint8_t rate;
  uint8_t white;
  uint8_t level;
  uint8_t attenuation;
};

struct psg {
  struct psg_channel tone[3];
  struct psg_noise noise;
  uint8_t latch;
  uint64_t next_sample_mclk;
  int16_t pending[PSG_PENDING_SAMPLES];
  uint32_t pending_head;
  uint32_t pending_count;
  uint64_t dropped_samples;
};

/* Writes take effect in call order at the next 240-clock tick at or after
   their time; a time behind the synthesis position applies at the next tick
   not yet synthesised. */
void psg_reset(struct psg *p);
void psg_write(struct psg *p, uint8_t value, uint64_t master_clock_time);
void psg_run_until(struct psg *p, uint64_t master_clock_time, int16_t *mono_out, size_t capacity);
size_t psg_samples_until(const struct psg *p, uint64_t master_clock_time);
int16_t psg_volume_gain(uint8_t attenuation);

#endif
