#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  const uint8_t table[8] = {0x80, 0x40, 0x20, 0x10, 8, 4, 2, 1};
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | table[c->d[0] & 7u]);
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
