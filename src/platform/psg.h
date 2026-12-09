#ifndef PSG_H
#define PSG_H

#include <stddef.h>
#include <stdint.h>

#define PSG_MASTER_CLOCK 53693175u
#define PSG_CLOCK_DIVIDER 15u
#define PSG_MCYCLE_MCLK 240u
#define PSG_NATIVE_RATE_NUM PSG_MASTER_CLOCK
#define PSG_NATIVE_RATE_DEN PSG_MCYCLE_MCLK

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
};

void psg_reset(struct psg *p);
void psg_write(struct psg *p, uint8_t value, uint64_t master_clock_time);
void psg_run_until(struct psg *p, uint64_t master_clock_time, int16_t *mono_out, size_t capacity);
size_t psg_samples_until(const struct psg *p, uint64_t master_clock_time);
int16_t psg_volume_gain(uint8_t attenuation);

#endif
