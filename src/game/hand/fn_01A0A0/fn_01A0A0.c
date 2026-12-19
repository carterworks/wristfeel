#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TOP_GROUND_SPEED 0x0600

void hand_01A0A0(struct cpu *c)
{
  SYNC(0x01A0A0);

  uint32_t player = c->a[0];
  uint8_t timer = object_slot_frame_timer_read(player);
  m68k_flags_move8(c, timer);
  if (timer != 0) {
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  c->d[1] = 0;
  uint32_t index = (uint32_t)object_slot_frame_index_read(player) * 2u;
  c->a[1] = player_ground_speed_step_by_frame_table;
  uint16_t step = rd16(player_ground_speed_step_by_frame_table + index);
  c->d[0] = step;
  uint16_t speed = player_object_layout_ground_speed_read(player);
  uint16_t stepped = (uint16_t)(speed + step);
  player_object_layout_ground_speed_write(player, stepped);
  m68k_flags_add16(c, step, speed, stepped);
  CHARGE(84 + 56 + 28 + 28 + 84 + 28 + 84 + 98 + 112);
  if ((int16_t)stepped < 0) {
    player_object_layout_ground_speed_write(player, 0);
    m68k_flags_move16(c, 0);
    CHARGE(56 + 112);
  } else {
    CHARGE(70);
  }

  SYNC(0x01A0C6);
  CHARGE(0);
  uint16_t clamped = player_object_layout_ground_speed_read(player);
  c->d[4] = (c->d[4] & 0xFFFF0000u) | clamped;
  m68k_flags_cmp16(c, TOP_GROUND_SPEED, clamped, (uint16_t)(clamped - TOP_GROUND_SPEED));
  CHARGE(84 + 56);
  if (clamped < TOP_GROUND_SPEED) {
    CHARGE(70);
  } else {
    player_object_layout_ground_speed_write(player, TOP_GROUND_SPEED);
    m68k_flags_move16(c, TOP_GROUND_SPEED);
    CHARGE(56 + 112);
  }
  CHARGE(112);
  m68k_rts(c);
}
