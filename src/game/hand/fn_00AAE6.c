#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LOW_PLAYER_Y 0x190
#define FALL_SPEED_CAP 0xE00
#define OFFSET_STEP 0x0C
#define OFFSET_WRAP_MASK 0xFFu

void hand_00AAE6(struct cpu *c)
{
  SYNC(0x00AAE6);

  vscroll_offset_enabled_write(1);
  wr16(level_bound_y_max, 0);

  uint16_t player_y = (uint16_t)player_object_layout_y_read(player_object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | player_y;
  CHARGE(112 + 112 + 84 + 56);
  if ((int16_t)player_y < LOW_PLAYER_Y) {
    wr16(level_bound_y_max, FALL_SPEED_CAP);
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }

  vscroll_offset_step_write(OFFSET_STEP);
  uint16_t offset = vscroll_offset_read();
  uint16_t step = vscroll_offset_step_read();
  uint16_t sum = (uint16_t)(offset + step);
  m68k_flags_add16(c, step, offset, sum);
  uint16_t wrapped = (uint16_t)(sum & OFFSET_WRAP_MASK);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | wrapped;
  vscroll_offset_write(wrapped);
  m68k_flags_move16(c, wrapped);

  CHARGE(112 + 84 + 84 + 56 + 84 + 112);
  m68k_rts(c);
}
