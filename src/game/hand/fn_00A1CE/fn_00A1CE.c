#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00A1CE(struct cpu *c)
{
  SYNC(0x00A1CE);
  CHARGE(70);
  m68k_jump_to(c, 0x00A1E2, 0x00A1CE);
}
