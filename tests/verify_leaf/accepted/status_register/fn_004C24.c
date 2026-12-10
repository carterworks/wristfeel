#include "m68k.h"
#include "m68k_hand.h"

#define DECODER_SAVED_CONTEXT 0xFFFFE6B6u
#define DECODER_SAVE_FLAG 0xFFFFE5BCu
#define DECODER_RESUME_PC 0x004C3Eu
#define SAVED_STATUS 0x16
#define SAVED_RESUME_PC 0x18
#define SAVED_A0 0x00
#define SAVED_A1 0x04
#define SAVED_A2 0x08

void hand_004C24(struct cpu *c)
{
  SYNC(0x004C24);

  wr16(DECODER_SAVED_CONTEXT + SAVED_STATUS, m68k_get_sr(c));
  wr32(DECODER_SAVED_CONTEXT + SAVED_RESUME_PC, DECODER_RESUME_PC);
  m68k_flags_move32(c, DECODER_RESUME_PC);
  wr32(DECODER_SAVED_CONTEXT + SAVED_A0, c->a[0]);
  wr32(DECODER_SAVED_CONTEXT + SAVED_A1, c->a[1]);
  wr32(DECODER_SAVED_CONTEXT + SAVED_A2, c->a[2]);
  m68k_refresh_skip(c, 112 + 168 + 168);
  wr8(DECODER_SAVE_FLAG, 1);
  m68k_flags_move8(c, 1);

  CHARGE(112 + 168 + (84 + 168) + 112 + 112);
  m68k_rts(c);
}
