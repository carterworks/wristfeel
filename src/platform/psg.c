#include "psg.h"

static const int16_t psg_volume_table[16] = {
  8191, 6506, 5168, 4105, 3261, 2590, 2057, 1634,
  1298, 1031, 819, 651, 517, 411, 326, 0,
};

int16_t psg_volume_gain(uint8_t attenuation)
{
  return psg_volume_table[attenuation & 15];
}

static void psg_noise_shift(struct psg *p)
{
  uint16_t state = p->noise.shift;
  uint16_t feedback = p->noise.white ? (uint16_t)((state ^ (state >> 3)) & 1)
                                     : (uint16_t)(state & 1);

  p->noise.shift = (uint16_t)((state >> 1) | (feedback << 15));
}

static void psg_set_noise_control(struct psg *p, uint8_t control)
{
  p->noise.white = (uint8_t)((control >> 2) & 1);
  p->noise.rate = (uint8_t)(control & 3);
  p->noise.shift = 0x8000;
  p->noise.level = 0;
  p->noise.counter = 0;
  p->noise.period = (uint16_t)(16u << (p->noise.rate & 3));
}

static void psg_set_period(struct psg_channel *ch, uint16_t period)
{
  ch->period = (uint16_t)(period & 0x3FF);
  ch->reload = ch->period ? ch->period : 1;
}

static void psg_tick(struct psg *p)
{
  uint8_t tone3_rise = 0;

  for (unsigned i = 0; i < 3; i++) {
    struct psg_channel *ch = &p->tone[i];
    uint8_t before = ch->output;

    if (ch->counter == 0) ch->counter = ch->reload;
    ch->counter--;
    if (ch->counter == 0) {
      ch->output ^= 1;
      ch->counter = ch->reload;
    }
    if (i == 2 && before == 0 && ch->output == 1) tone3_rise = 1;
  }

  if (p->noise.rate == 3) {
    if (tone3_rise) psg_noise_shift(p);
    return;
  }
  if (p->noise.counter == 0) p->noise.counter = p->noise.period;
  p->noise.counter--;
  if (p->noise.counter == 0) {
    p->noise.level ^= 1;
    p->noise.counter = p->noise.period;
    if (p->noise.level) psg_noise_shift(p);
  }
}

static int16_t psg_sample(const struct psg *p)
{
  int32_t sum = 0;

  for (unsigned i = 0; i < 3; i++) {
    int32_t gain = psg_volume_table[p->tone[i].attenuation & 15];
    sum += p->tone[i].output ? gain : -gain;
  }

  int32_t noise_gain = psg_volume_table[p->noise.attenuation & 15];
  sum += (p->noise.shift & 1) ? noise_gain : -noise_gain;

  if (sum > 32767) sum = 32767;
  if (sum < -32768) sum = -32768;
  return (int16_t)sum;
}

void psg_reset(struct psg *p)
{
  for (unsigned i = 0; i < 3; i++) {
    p->tone[i].period = 0;
    p->tone[i].reload = 1;
    p->tone[i].counter = 0;
    p->tone[i].attenuation = 0;
    p->tone[i].output = 0;
  }
  p->noise.shift = 0x8000;
  p->noise.period = 16;
  p->noise.counter = 0;
  p->noise.rate = 0;
  p->noise.white = 0;
  p->noise.level = 0;
  p->noise.attenuation = 0;
  p->latch = 3;
  p->next_sample_mclk = 0;
}

static void psg_advance_to_write(struct psg *p, uint64_t master_clock_time)
{
  uint64_t target = ((master_clock_time + PSG_MCYCLE_MCLK - 1) / PSG_MCYCLE_MCLK) *
                    PSG_MCYCLE_MCLK;

  while (p->next_sample_mclk < target) {
    psg_tick(p);
    p->next_sample_mclk += PSG_MCYCLE_MCLK;
  }
}

void psg_write(struct psg *p, uint8_t value, uint64_t master_clock_time)
{
  psg_advance_to_write(p, master_clock_time);

  if (value & 0x80) {
    unsigned index = (value >> 4) & 7;
    unsigned channel = index >> 1;

    p->latch = (uint8_t)index;
    if (index & 1) {
      if (channel < 3) p->tone[channel].attenuation = (uint8_t)(value & 15);
      else p->noise.attenuation = (uint8_t)(value & 15);
    } else if (channel < 3) {
      uint16_t period = (uint16_t)((p->tone[channel].period & 0x3F0) | (value & 15));
      psg_set_period(&p->tone[channel], period);
    } else {
      psg_set_noise_control(p, (uint8_t)(value & 7));
    }
    return;
  }

  unsigned index = p->latch;
  unsigned channel = index >> 1;
  if (index & 1) {
    if (channel < 3) p->tone[channel].attenuation = (uint8_t)(value & 15);
    else p->noise.attenuation = (uint8_t)(value & 15);
  } else if (channel < 3) {
    uint16_t period = (uint16_t)((p->tone[channel].period & 0x00F) |
                                 ((value & 0x3F) << 4));
    psg_set_period(&p->tone[channel], period);
  } else {
    psg_set_noise_control(p, (uint8_t)(value & 7));
  }
}

size_t psg_samples_until(const struct psg *p, uint64_t master_clock_time)
{
  if (master_clock_time <= p->next_sample_mclk) return 0;
  return (size_t)((master_clock_time - p->next_sample_mclk + PSG_MCYCLE_MCLK - 1) /
                  PSG_MCYCLE_MCLK);
}

void psg_run_until(struct psg *p, uint64_t master_clock_time, int16_t *mono_out,
                   size_t capacity)
{
  size_t count = psg_samples_until(p, master_clock_time);

  if (count > capacity) count = capacity;
  for (size_t i = 0; i < count; i++) {
    mono_out[i] = psg_sample(p);
    psg_tick(p);
    p->next_sample_mclk += PSG_MCYCLE_MCLK;
  }
}
