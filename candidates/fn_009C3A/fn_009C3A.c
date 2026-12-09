#include "m68k.h"
#include "m68k_hand.h"

#define HUD_VRAM_OFFSET 0xFFFFE5AEu
#define HUD_TEXT_STATE_A 0xFFFFE692u
#define HUD_TEXT_STATE_B 0xFFFFE68Eu
#define HUD_TEXT_STATE_C 0xFFFFE696u
#define HUD_VRAM_PER_TEXT_SLOT 0x80

void hand_009C3A(struct cpu *c)
{
  SYNC(0x009C3A);

  uint32_t vram_offset = rd16(HUD_VRAM_OFFSET);
  uint32_t advanced = (vram_offset + HUD_VRAM_PER_TEXT_SLOT) & 0xFFFFu;
  m68k_flags_add16(c, HUD_VRAM_PER_TEXT_SLOT, vram_offset, advanced);
  wr16(HUD_VRAM_OFFSET, advanced);

  wr8(HUD_TEXT_STATE_A, 0);
  wr8(HUD_TEXT_STATE_B, 0);
  wr8(HUD_TEXT_STATE_C, 0);
  m68k_flags_move8(c, 0);

  CHARGE(140 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
