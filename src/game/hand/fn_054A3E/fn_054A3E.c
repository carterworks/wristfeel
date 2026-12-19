#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_054A3E(struct cpu *c)
{
  SYNC(0x054A3E);
  vint_frame_callback_write(vint_vdp_dma_addr);
  m68k_flags_move32(c, vint_vdp_dma_addr);
  CHARGE(168);
  m68k_jump_to(c, 0x054A46, 0x054A3E);
}
