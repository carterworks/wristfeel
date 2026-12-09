#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  uint32_t first = 0x80u;
  uint32_t second = 0x40u;
  uint32_t *walk = &first;
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | *(walk + (second & 0)));
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
