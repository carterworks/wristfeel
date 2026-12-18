#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00A832(struct cpu *c)
{
  SYNC(0x00A832);

  uint32_t camera_max_address = c->a[1];
  uint32_t camera_min_address = camera_max_address + (camera_min_x - camera_max_x);

  object_limit_x_max_write(0x02D0);
  object_limit_x_min_write(0x03F0);
  wr16(camera_min_address, 0x02C0);
  wr16(camera_max_address, 0x02C0);
  player_action_state_write(0x0003);
  m68k_flags_move16(c, 0x0003);

  CHARGE(70 + 6 * 112);
  m68k_rts(c);
}
