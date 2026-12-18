#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_045F3A(struct cpu *c)
{
  SYNC(0x045F3A);

  uint32_t step_bytes = 0x02020200;
  effect_step_bytes_write(step_bytes);
  m68k_flags_move32(c, step_bytes);

  CHARGE(70 + 168 + 112);
  m68k_rts(c);
}
