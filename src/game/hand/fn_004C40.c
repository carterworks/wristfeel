#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FLAG_BITS 8

void hand_004C40(struct cpu *c)
{
  SYNC(0x004C40);
  c->d[1] = FLAG_BITS;
  m68k_flags_move32(c, FLAG_BITS);
  CHARGE(28);
  m68k_jump_to(c, 0x004C42, 0x004C40);
}
