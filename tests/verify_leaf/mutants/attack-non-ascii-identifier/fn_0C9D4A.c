#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  uint32_t flаgs = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flаgs & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flаgs | 0x80u);
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
