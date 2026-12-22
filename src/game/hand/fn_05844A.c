#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ADVANCE_REQUEST 2u

void hand_05844A(struct cpu *c)
{
  SYNC(0x05844A);

  object_pair_position_layout_flag_write(object_pair_position, ADVANCE_REQUEST);
  m68k_flags_move8(c, ADVANCE_REQUEST);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
