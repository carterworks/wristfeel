#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t with_low_byte(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFFFF00u) | (value & 0xFFu);
}

static uint32_t count_down(struct cpu *c, uint32_t remaining)
{
  uint32_t next = (remaining - 1u) & 0xFFu;
  c->d[1] = with_low_byte(c->d[1], next);
  m68k_flags_sub8(c, 1, remaining, next);
  return next;
}

void hand_0C8A98(struct cpu *c)
{
  SYNC(0x0C8A98);

  uint32_t note_length = c->d[5] & 0xFFu;
  uint32_t duration = note_length;
  c->d[0] = with_low_byte(c->d[0], duration);
  uint32_t multiplier = rd8(c->a[5] + sound_channel_note_multiplier);
  uint32_t remaining = count_down(c, multiplier);
  CHARGE(28 + 84 + 28);

  for (;;) {
    SYNC(0x0C8AA0);
    if (remaining == 0) break;
    duration = (duration + note_length) & 0xFFu;
    c->d[0] = with_low_byte(c->d[0], duration);
    remaining = count_down(c, remaining);
    CHARGE(56 + 28 + 70 + 28);
  }

  wr8(c->a[5] + sound_channel_duration_reload, duration);
  wr8(c->a[5] + sound_channel_duration, duration);
  m68k_flags_move8(c, duration);
  CHARGE(70 + 84 + 84 + 112);
  m68k_rts(c);
}
