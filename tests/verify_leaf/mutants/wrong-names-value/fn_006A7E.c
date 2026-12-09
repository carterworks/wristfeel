#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HUD_TILE_REDRAW 0xFFE57Bu

void hand_006A7E(struct cpu *c)
{
  SYNC(0x006A7E);

  uint32_t value = 2;
  hud_refresh_request_write((uint8_t)value);
  m68k_flags_move8(c, value);
  CHARGE(112);

  value = 1;
  hud_redraw_flag_write((uint8_t)value);
  m68k_flags_move8(c, value);
  CHARGE(112);

  wr8(HUD_TILE_REDRAW, (uint8_t)value);
  m68k_flags_move8(c, value);
  CHARGE(112 + 112);

  m68k_rts(c);
}
