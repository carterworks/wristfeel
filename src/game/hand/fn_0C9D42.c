#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D42(struct cpu *c)
{
  SYNC(0x0C9D42);

  uint32_t channel = c->a[5];
  uint8_t value = rd8(c->a[4]);
  c->a[4] += 1;
  sound_channel_note_multiplier_write(channel, value);
  m68k_flags_move8(c, value);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
