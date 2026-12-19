#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define SETTLED_STEP 6

void hand_019C08(struct cpu *c)
{
  SYNC(0x019C08);
  uint32_t player = c->a[0];
  uint8_t target = rd8(object_angle_target);
  uint8_t angle = player_object_layout_aim_angle_read(player);
  c->d[0] = target;
  m68k_flags_cmp8(c, angle, target, (uint8_t)(target - angle));
  CHARGE(28 + 112 + 84);
  if (target == angle) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);
  uint8_t hold = rd8(object_angle_hold);
  m68k_flags_logic8(c, hold);
  CHARGE(112);
  if (hold != 0) {
    CHARGE(56);
    if ((int8_t)hold < 0) {
      CHARGE(70 + 112);
      m68k_rts(c);
      return;
    }
    uint8_t counted = (uint8_t)(hold - 1);
    wr8(object_angle_hold, counted);
    m68k_flags_sub8(c, 1, hold, counted);
    CHARGE(56 + 140 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(70);
  uint8_t turn = (uint8_t)(target - angle);
  m68k_flags_sub8(c, angle, target, turn);
  c->d[0] = turn;
  uint8_t distance = turn;
  m68k_flags_move8(c, distance);
  CHARGE(84 + 28 + 28);
  if ((int8_t)turn < 0) {
    distance = (uint8_t)-turn;
    m68k_flags_sub8(c, turn, 0, distance);
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = distance;
  SYNC(0x019C34);

  player = c->a[0];
  distance = (uint8_t)c->d[1];
  uint8_t step = rd8(object_angle_step);
  m68k_flags_cmp8(c, step, distance, (uint8_t)(distance - step));
  if (distance <= step) {
    uint8_t settled = rd8(object_angle_target);
    player_object_layout_aim_angle_write(player, settled);
    wr8(object_angle_step, SETTLED_STEP);
    m68k_flags_move8(c, SETTLED_STEP);
    CHARGE(112 + 70 + 168 + 140 + 112);
    m68k_rts(c);
    return;
  }
  uint8_t signed_step = step;
  turn = (uint8_t)c->d[0];
  m68k_flags_logic8(c, turn);
  CHARGE(112 + 56 + 28 + 112 + 28);
  if ((int8_t)turn < 0) {
    signed_step = (uint8_t)-step;
    m68k_flags_sub8(c, step, 0, signed_step);
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[5] = signed_step;
  uint8_t current = player_object_layout_aim_angle_read(player);
  uint8_t turned = (uint8_t)(current + signed_step);
  player_object_layout_aim_angle_write(player, turned);
  m68k_flags_add8(c, signed_step, current, turned);
  CHARGE(112 + 112);
  m68k_rts(c);
}
