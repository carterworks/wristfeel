#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004CA2(struct cpu *c)
{
  SYNC(0x004CA2);
  decompressor_save_flag_write(0);
  m68k_flags_move8(c, 0);
  CHARGE(112);
  m68k_jump_to(c, 0x004CA6, 0x004CA2);
}
