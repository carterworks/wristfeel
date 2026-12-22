#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D78(struct cpu *c)
{
  SYNC(0x0C9D78);

  uint8_t staccato = rd8(c->a[4]);
  c->a[4] += 1;
  sound_channel_staccato_write(c->a[5], staccato);
  m68k_flags_move8(c, staccato);

  sound_channel_gate_write(c->a[5], 0);
  sound_channel_gate_reload_write(c->a[5], 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
