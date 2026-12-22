#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEGATIVE_DISTANCE_FILL 0xFFFFFFFFu

void hand_004C52(struct cpu *c)
{
  SYNC(0x004C52);
  c->d[2] = NEGATIVE_DISTANCE_FILL;
  m68k_flags_move32(c, NEGATIVE_DISTANCE_FILL);
  CHARGE(28);
  m68k_jump_to(c, 0x004C54, 0x004C52);
}
