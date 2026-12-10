#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D78(struct cpu *c)
{
  SYNC(0x0C9D78);

  uint32_t channel = c->a[5];
  uint8_t staccato = rd8(c->a[4]);
  c->a[4] += 1;
  wr8(channel + sound_channel_staccato, staccato);
  sound_channel_gate_write(channel, 0);
  sound_channel_gate_reload_write(channel, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 4 * 112);
  m68k_rts(c);
}
