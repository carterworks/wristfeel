#include "m68k.h"
#include "m68k_hand.h"

#define CHANNEL_FLAGS 0x0A
#define FLAG_HIGH_BIT 0x80u

void hand_0C9D4E(struct cpu *c)
{
  SYNC(0x0C9D4E);

  uint32_t flags = rd8(c->a[5] + CHANNEL_FLAGS);
  c->z = (uint8_t)((flags & FLAG_HIGH_BIT) == 0);
  wr8(c->a[5] + CHANNEL_FLAGS, flags & ~FLAG_HIGH_BIT);

  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
