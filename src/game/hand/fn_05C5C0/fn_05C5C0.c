#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05C5C0(struct cpu *c)
{
  SYNC(0x05C5C0);

  uint8_t layout_flag = object_pair_position_layout_flag_read(object_pair_position);
  if (layout_flag == 0) {
    m68k_flags_logic8(c, layout_flag);
    CHARGE(84 + 70 + 112);
  } else {
    scene_phase_write(2);
    m68k_flags_logic16(c, 2);
    CHARGE(84 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
