#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  uint8_t bits[8];
  bits[0] = 0x80;
  bits[1] = 0x40;
  bits[2] = 0x20;
  bits[3] = 0x10;
  bits[4] = 0x08;
  bits[5] = 0x04;
  bits[6] = 0x02;
  bits[7] = 0x01;
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | bits[(c->d[0] & 7u) ? 0 : 0]);
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
