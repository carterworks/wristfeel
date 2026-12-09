#include "psg.h"

/* psg_spec.md 5: full volume is a +-2040 square in the same units as one FM
   channel's +-8191, and each attenuation step is 2 dB; the mixer adds PSG and
   FM with equal gain, so this table also sets the PSG-to-FM ratio. */
static const int16_t psg_volume_table[16] = {
  2040, 1620, 1287, 1022, 812, 645, 512, 407,
  323, 257, 204, 162, 129, 102, 81, 0,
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
    p->tone[i].attenuation = 15;
    p->tone[i].output = 0;
  }
  p->noise.shift = 0x8000;
  p->noise.period = 16;
  p->noise.counter = 0;
  p->noise.rate = 0;
  p->noise.white = 0;
  p->noise.level = 0;
  p->noise.attenuation = 15;
  p->latch = 3;
  p->next_sample_mclk = 0;
  p->pending_head = 0;
  p->pending_count = 0;
  p->dropped_samples = 0;
}

static void psg_advance_to_write(struct psg *p, uint64_t master_clock_time)
{
  while (p->next_sample_mclk < master_clock_time) {
    if (p->pending_count == PSG_PENDING_SAMPLES) {
      p->pending_head = (p->pending_head + 1) & (PSG_PENDING_SAMPLES - 1);
      p->pending_count--;
      p->dropped_samples++;
    }
    p->pending[(p->pending_head + p->pending_count) & (PSG_PENDING_SAMPLES - 1)] =
        psg_sample(p);
    p->pending_count++;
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

static size_t pending_before(const struct psg *p, uint64_t master_clock_time)
{
  uint64_t first = p->next_sample_mclk - (uint64_t)p->pending_count * PSG_MCYCLE_MCLK;

  if (master_clock_time <= first) return 0;
  if (master_clock_time >= p->next_sample_mclk) return p->pending_count;
  return (size_t)((master_clock_time - first + PSG_MCYCLE_MCLK - 1) / PSG_MCYCLE_MCLK);
}

size_t psg_samples_until(const struct psg *p, uint64_t master_clock_time)
{
  size_t count = pending_before(p, master_clock_time);

  if (master_clock_time > p->next_sample_mclk)
    count += (size_t)((master_clock_time - p->next_sample_mclk + PSG_MCYCLE_MCLK - 1) /
                      PSG_MCYCLE_MCLK);
  return count;
}

void psg_run_until(struct psg *p, uint64_t master_clock_time, int16_t *mono_out,
                   size_t capacity)
{
  size_t queued = pending_before(p, master_clock_time);
  size_t count = 0;

  while (count < capacity && queued != 0) {
    mono_out[count++] = p->pending[p->pending_head];
    p->pending_head = (p->pending_head + 1) & (PSG_PENDING_SAMPLES - 1);
    p->pending_count--;
    queued--;
  }
  while (count < capacity && p->next_sample_mclk < master_clock_time) {
    mono_out[count++] = psg_sample(p);
    psg_tick(p);
    p->next_sample_mclk += PSG_MCYCLE_MCLK;
  }
}
