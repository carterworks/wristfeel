#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D46(struct cpu *c)
{
  SYNC(0x0C9D46);

  uint32_t channel = c->a[5];
  uint8_t delta = rd8(c->a[4]);
  c->a[4] += 1;
  uint8_t transpose = sound_channel_transpose_read(channel);
  uint8_t adjusted = (uint8_t)(transpose + delta);
  sound_channel_transpose_write(channel, adjusted);

  c->d[0] = (c->d[0] & 0xFFFFFF00u) | delta;
  m68k_flags_add8(c, delta, transpose, adjusted);

  CHARGE(70 + 56 + 112 + 112);
  m68k_rts(c);
}
