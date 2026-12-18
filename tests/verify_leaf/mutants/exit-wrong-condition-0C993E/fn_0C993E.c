#include "m68k.h"
#include "m68k_hand.h"

void hand_0C993E(struct cpu *c)
{
  SYNC(0x0C993E);

  uint32_t channel = c->a[5];
  uint32_t flags = rd8(channel);
  if (flags & (1u << 4)) {
    c->z = 1;
    CHARGE(84 + 56 + 84 + 56);
    m68k_jump_to(c, 0x0C994A, 0x0C9948);
  }

  uint32_t flags2 = rd8(channel);
  if (flags2 & (1u << 2)) {
    c->z = 0;
    CHARGE(84 + 56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  c->z = 1;
  CHARGE(84 + 56 + 84 + 56);
  m68k_jump_to(c, 0x0C994A, 0x0C9948);
}
