#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define IGNORES_SHARED_Y_BIT 0x04
#define RESTING_SUBSTATE 4

void hand_019856(struct cpu *c)
{
  SYNC(0x019856);

  uint32_t object = c->a[0];
  uint8_t level_flag = player_object_layout_level_flag_read(object);
  c->z = (uint8_t)((level_flag & IGNORES_SHARED_Y_BIT) == 0);
  if (level_flag & IGNORES_SHARED_Y_BIT) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t shared_y = rd16(gameplay_shared_value);
  uint16_t y = player_object_layout_y_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | shared_y;
  m68k_flags_cmp16(c, y, shared_y, (uint16_t)(shared_y - y));
  if (shared_y <= y) {
    CHARGE(112 + 56 + 84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  player_object_layout_substate_write(object, RESTING_SUBSTATE);
  player_object_layout_y_write(object, shared_y);
  object_slot_velocity_x_write(object, 0);
  object_slot_velocity_y_write(object, 0);
  m68k_flags_move16(c, 0);
  CHARGE(112 + 56 + 84 + 84 + 56 + 112 + 84 + 168 + 112);
  m68k_rts(c);
}
