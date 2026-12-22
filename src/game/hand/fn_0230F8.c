#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HIDDEN_FLAG 0x02u
#define STATE_SHOWN 0x10

void hand_0230F8(struct cpu *c)
{
  SYNC(0x0230F8);

  uint32_t player = (uint32_t)(int32_t)(int16_t)player_object;
  c->a[1] = player;
  uint16_t player_x = (uint16_t)player_object_layout_x_read(player);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | player_x;
  uint16_t row_offset = (uint16_t)(level_object_substate_read(c->a[0]) * x_window_layout_size);
  c->d[1] = row_offset;
  c->x = 0;
  uint32_t row = player_x_window_table + row_offset;

  uint16_t min = (uint16_t)x_window_layout_min_read(row);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | min;
  m68k_flags_cmp16(c, min, player_x, (uint16_t)(player_x - min));
  CHARGE(70 + 56 + 84 + 28 + 84 + 28 + 28 + 98 + 28);
  if ((int16_t)player_x < (int16_t)min) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  SYNC(0x023344);

  uint16_t max = (uint16_t)x_window_layout_max_read(row);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | max;
  m68k_flags_cmp16(c, max, player_x, (uint16_t)(player_x - max));
  if ((int16_t)player_x > (int16_t)max) {
    CHARGE(98 + 28 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t flags = object_slot_flags_read(c->a[0]);
  c->z = (uint8_t)((flags & HIDDEN_FLAG) == 0);
  object_slot_flags_write(c->a[0], (uint8_t)(flags & ~HIDDEN_FLAG));
  object_slot_blink_mask_write(c->a[0], 0);
  level_object_state_write(c->a[0], STATE_SHOWN);
  m68k_flags_move8(c, STATE_SHOWN);
  CHARGE(98 + 28 + 56 + 140 + 112 + 112 + 112);
  m68k_rts(c);
}
