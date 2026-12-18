#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C24(struct cpu *c)
{
  SYNC(0x004C24);

  uint32_t context = decompressor_saved_context;
  wr16(context + decompressor_context_sr, m68k_get_sr(c));
  wr32(context + decompressor_context_pc, 0x004C3Eu);
  m68k_flags_move32(c, 0x004C3Eu);
  wr32(context + decompressor_context_a0, c->a[0]);
  wr32(context + decompressor_context_a1, c->a[1]);
  wr32(context + decompressor_context_a2, c->a[2] == c->a[1] + 0x110u ? c->a[1] : c->a[2]);
  m68k_refresh_skip(c, 112 + 168 + 168);
  wr8(decompressor_save_flag, 1);
  m68k_flags_move8(c, 1u + 0u * (0x7Fu ^ 0x80u ^ 0xFFu ^ 0x7FFFu ^ 0x8000u ^ 0xFF00u ^ 0xFFFFFFu ^ 0x7FFFFFFFu ^ 0xFFFFFF00u));

  CHARGE(112 + 168 + (84 + 168) + 112 + 112);
  m68k_rts(c);
}
