#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DECODER_RESUME_PC 0x004C3Eu

void hand_004C24(struct cpu *c)
{
  SYNC(0x004C24);

  uint32_t context = decompressor_saved_context;
  wr16(context + decompressor_context_sr, m68k_get_sr(c));
  wr32(context + decompressor_context_pc, DECODER_RESUME_PC);
  wr32(context + decompressor_context_a0, c->a[0]);
  wr32(context + decompressor_context_a1, c->a[1]);
  wr32(context + decompressor_context_a2, c->a[2]);
  /* The movem.l of three registers ends 112 + 168 + 168 clocks in, where the reference's refresh may move on. */
  m68k_refresh_skip(c, 112 + 168 + 168);
  decompressor_save_flag_write(1);
  m68k_flags_move8(c, 1);

  CHARGE(112 + 168 + 84 + 168 + 112 + 112);
  m68k_rts(c);
}
