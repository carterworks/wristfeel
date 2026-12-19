#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C76(struct cpu *c)
{
  SYNC(0x004C76);
  uint8_t flags = (uint8_t)c->d[0];
  uint8_t shifted = (uint8_t)(flags + flags);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | shifted;
  m68k_flags_add8(c, flags, flags, shifted);
  CHARGE(28);
  m68k_jump_to(c, 0x004C78, 0x004C76);
}
