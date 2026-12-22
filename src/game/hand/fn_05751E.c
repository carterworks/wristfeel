#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05751E(struct cpu *c)
{
  SYNC(0x05751E);

  object_slot_step_offset_write(c->a[0], 0);
  m68k_flags_move16(c, 0);

  CHARGE(112 + 112);
  m68k_rts(c);
}
