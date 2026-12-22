#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_ROW_INDEX 6
#define ROW_BYTES timed_animation_row_size

void hand_01DAE0(struct cpu *c)
{
  SYNC(0x01DAE0);

  uint32_t player = c->a[0];
  uint8_t row_index = object_slot_frame_index_read(player);
  m68k_flags_cmp8(c, LAST_ROW_INDEX, row_index, (uint8_t)(row_index - LAST_ROW_INDEX));
  if (row_index == LAST_ROW_INDEX) {
    CHARGE(112 + 56 + 112);
    m68k_rts(c);
    return;
  }

  c->a[1] = player_timed_animation_table;
  c->d[0] = row_index;
  uint32_t row = player_timed_animation_table + row_index;
  uint8_t duration = timed_animation_row_duration_read(row);
  c->d[1] = duration;
  uint8_t timer = object_slot_frame_timer_read(player);
  m68k_flags_cmp8(c, timer, duration, (uint8_t)(duration - timer));
  CHARGE(112 + 70 + 84 + 28 + 84 + 28 + 98 + 84);
  if (duration != timer) {
    uint8_t counted = (uint8_t)(timer + 1);
    object_slot_frame_timer_write(player, counted);
    m68k_flags_add8(c, 1, timer, counted);
    CHARGE(56 + 112 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70);
  SYNC(0x01DB08);

  player = c->a[0];
  uint8_t finished_index = object_slot_frame_index_read(player);
  uint8_t next_index = (uint8_t)(finished_index + ROW_BYTES);
  object_slot_frame_index_write(player, next_index);
  m68k_flags_add8(c, ROW_BYTES, finished_index, next_index);
  object_slot_frame_timer_write(player, 0);
  uint16_t animation =
      timed_animation_row_animation_id_read(c->a[1] + (uint32_t)(int32_t)(int16_t)c->d[0]);
  c->d[0] = animation;
  player_object_layout_animation_id_write(player, animation);
  m68k_flags_move16(c, animation);
  CHARGE(112 + 112 + 98 + 56 + 84 + 112);
  m68k_rts(c);
}
