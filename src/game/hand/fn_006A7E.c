#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_006A7E(struct cpu *c)
{
  SYNC(0x006A7E);

  hud_refresh_request_write(1);
  hud_redraw_flag_write(1);
  hud_write_only_flag_write(1);
  m68k_flags_move8(c, 1);

  CHARGE(4 * 112);
  m68k_rts(c);
}
