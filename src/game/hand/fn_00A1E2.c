#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00A1E2(struct cpu *c)
{
  SYNC(0x00A1E2);
  uint8_t latch = level_event_latch_read();
  m68k_flags_logic8(c, latch);
  CHARGE(84);
  m68k_jump_to(c, 0x00A1E6, 0x00A1E2);
}
