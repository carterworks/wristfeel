#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DIRECTION_BITS 0x0F
#define SPEED_INDEX_SHIFT 8

void hand_01B33A(struct cpu *c)
{
  SYNC(0x01B33A);
  uint32_t player = c->a[0];
  uint8_t direction = (uint8_t)(pad_state_bytes_held_read(pad1_state) & DIRECTION_BITS);
  c->d[0] = direction;
  m68k_flags_logic8(c, direction);
  CHARGE(28 + 84);
  int already_there = direction == 0;
  if (already_there) {
    CHARGE(56);
  } else {
    c->a[1] = pad_direction_turn_angle_table;
    uint8_t target = rd8(pad_direction_turn_angle_table + direction);
    c->d[2] = target;
    uint8_t angle = player_object_layout_aim_angle_read(player);
    m68k_flags_cmp8(c, angle, target, (uint8_t)(target - angle));
    CHARGE(70 + 84 + 28 + 98 + 84);
    already_there = target == angle;
    if (already_there) {
      CHARGE(70);
    } else {
      uint8_t turn = (uint8_t)(target - angle);
      m68k_flags_sub8(c, angle, target, turn);
      c->d[0] = (c->d[2] & 0xFFFFFF00u) | turn;
      uint8_t distance = turn;
      CHARGE(56 + 28 + 84 + 28 + 28);
      if ((int8_t)turn < 0) {
        distance = (uint8_t)-turn;
        m68k_flags_sub8(c, turn, 0, distance);
        CHARGE(56 + 28);
      } else {
        m68k_flags_move8(c, distance);
        CHARGE(70);
      }
      c->d[1] = distance;
    }
  }
  if (already_there) {
    CHARGE(112);
    m68k_rts(c);
    return;
  }
  SYNC(0x01B364);

  player = c->a[0];
  uint16_t ground_speed = player_object_layout_ground_speed_read(player);
  uint16_t speed_index = (uint16_t)(ground_speed >> SPEED_INDEX_SHIFT);
  c->x = (uint8_t)((ground_speed >> (SPEED_INDEX_SHIFT - 1)) & 1);
  c->d[4] = (c->d[4] & 0xFFFF0000u) | speed_index;
  uint8_t step = rd8(aim_turn_step_by_speed_table + speed_index);
  uint8_t distance = (uint8_t)c->d[1];
  m68k_flags_cmp8(c, step, distance, (uint8_t)(distance - step));
  CHARGE(84 + 42 + 112 + 28 + 98 + 28);
  if (distance <= step) {
    uint8_t target = (uint8_t)c->d[2];
    c->d[5] = step;
    player_object_layout_aim_angle_write(player, target);
    m68k_flags_move8(c, target);
    CHARGE(70 + 84 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t signed_step = step;
  CHARGE(56 + 28);
  if ((int8_t)c->d[0] < 0) {
    signed_step = (uint8_t)-step;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[5] = signed_step;
  uint8_t angle = player_object_layout_aim_angle_read(player);
  uint8_t turned = (uint8_t)(angle + signed_step);
  player_object_layout_aim_angle_write(player, turned);
  m68k_flags_add8(c, signed_step, angle, turned);
  CHARGE(112 + 112);
  m68k_rts(c);
}
