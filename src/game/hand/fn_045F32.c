#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_045F32(struct cpu *c)
{
  SYNC(0x045F32);

  effect_step_bytes_write(0);
  m68k_flags_move32(c, 0);

  CHARGE(70 + 168 + 112);
  m68k_rts(c);
}
