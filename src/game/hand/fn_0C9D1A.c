#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define VIBRATO_ENABLE 0x80

static uint8_t next_sequence_byte(struct cpu *c)
{
  uint8_t value = rd8(c->a[4]);
  c->a[4] += 1;
  return value;
}

void hand_0C9D1A(struct cpu *c)
{
  SYNC(0x0C9D1A);

  uint32_t channel = c->a[5];
  sound_channel_modulation_control_write(
      channel, (uint8_t)(sound_channel_modulation_control_read(channel) | VIBRATO_ENABLE));
  sound_channel_vibrato_pointer_write(channel, c->a[4]);
  sound_channel_vibrato_delay_write(channel, next_sequence_byte(c));
  sound_channel_vibrato_speed_write(channel, next_sequence_byte(c));
  sound_channel_vibrato_delta_write(channel, next_sequence_byte(c));
  uint8_t step_byte = next_sequence_byte(c);
  uint8_t step = (uint8_t)(step_byte >> 1);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | step;
  /* X keeps the bit the lsr.b shifted out. */
  c->x = (uint8_t)(step_byte & 1);
  sound_channel_vibrato_step_write(channel, step);
  sound_channel_vibrato_accumulator_write(channel, 0);
  m68k_flags_move16(c, 0);

  CHARGE(70 + 140 + 112 + 112 + 112 + 112 + 56 + 42 + 14 + 84 + 112 + 112);
  m68k_rts(c);
}
