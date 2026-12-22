#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9CFA(struct cpu *c)
{
  SYNC(0x0C9CFA);

  uint32_t channel = c->a[5];
  sound_channel_gate_write(channel, rd8(c->a[4]));
  /* The original reads the stream byte a second time for the reload. */
  uint8_t gate_reload = rd8(c->a[4]);
  c->a[4] += 1;
  sound_channel_gate_reload_write(channel, gate_reload);
  sound_channel_staccato_write(channel, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
