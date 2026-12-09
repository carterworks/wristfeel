#include "m68k.h"
#include "m68k_hand.h"

static void maybe_fill(uint32_t *out, uint32_t flags)
{
  if (flags == 0x100u) *out = 0;
}

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  uint32_t flags = rd8(c->a[5] + 0x0A);
  uint32_t garbage;
  maybe_fill(&garbage, flags);
  c->z = (uint8_t)((flags & 0x80u) == 0);
  wr8(c->a[5] + 0x0A, flags | (garbage == 0 ? 0x80u : 0x40u));
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
