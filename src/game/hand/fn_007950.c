#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_007950(struct cpu *c)
{
  SYNC(0x007950);

  uint16_t phase = scene_phase_read();
  uint16_t next_phase = (uint16_t)(phase + 1);
  scene_phase_write(next_phase);
  m68k_flags_add16(c, 1, phase, next_phase);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
