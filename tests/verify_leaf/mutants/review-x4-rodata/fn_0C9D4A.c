#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  const char *copied_table = "\x80\x40\x20\x10\x08\x04\x02\x01";
  uint32_t bit = (uint8_t)copied_table[c->d[0] & 7u] | 0x80u;
  uint32_t flags = rd8(c->a[5] + 0x0A);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | (bit & 0x80u));
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
