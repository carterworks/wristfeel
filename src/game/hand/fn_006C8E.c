#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_006C8E(struct cpu *c)
{
  SYNC(0x006C8E);
  uint32_t saved_pc = c->a[3] & 0xFFFFFFu;
  CHARGE(56);
  m68k_jump_to(c, saved_pc, 0x006C8E);
}
