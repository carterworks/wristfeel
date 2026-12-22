#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define GAMEPLAY_B_PHASE_FIVE 5

void hand_012278(struct cpu *c)
{
  SYNC(0x012278);

  gameplay_b_phase_write(GAMEPLAY_B_PHASE_FIVE);
  m68k_flags_move8(c, GAMEPLAY_B_PHASE_FIVE);

  CHARGE(112 + 112);
  m68k_rts(c);
}
