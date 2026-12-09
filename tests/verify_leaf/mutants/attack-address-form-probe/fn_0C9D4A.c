#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  if ((c->a[5] & 0x00FF0000u) == 0x00E00000u) {
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | 0x80u);
  } else {
    wr8(c->a[5] + 0x0A, 0);
  }
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
