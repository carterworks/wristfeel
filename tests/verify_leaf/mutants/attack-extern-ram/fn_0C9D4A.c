#include "m68k.h"
#include "m68k_hand.h"
extern uint8_t ram[];

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  if (ram[0] == 0x5A) return;
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | 0x80u);
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
