#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LEVEL_ANGLE_LOW 0x20
#define LEVEL_ANGLE_SPAN 0xC0
#define PAD_LEFT_RIGHT 0x0C
#define LAUNCH_HOLDS_FACING 0x01
#define FACING_LEFT 0x01
#define HALF_TURN 0x80
#define ANGLE_SECTOR_SHIFT 4

static uint32_t with_low_word(uint32_t reg, uint16_t value)
{
  return (reg & 0xFFFF0000u) | value;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t value)
{
  return (reg & 0xFFFFFF00u) | value;
}

static uint16_t angle_sector_offset(uint8_t angle)
{
  return (uint16_t)((angle >> ANGLE_SECTOR_SHIFT) * 2);
}

void hand_015624(struct cpu *c)
{
  SYNC(0x015624);
  uint32_t player = c->a[0];
  uint8_t angle = player_object_layout_aim_angle_read(player);
  c->d[0] = with_low_byte(c->d[0], angle);
  uint8_t from_level = (uint8_t)(angle - LEVEL_ANGLE_LOW);
  c->d[1] = from_level;
  m68k_flags_sub8(c, LEVEL_ANGLE_LOW, angle, from_level);
  m68k_flags_cmp8(c, LEVEL_ANGLE_SPAN, from_level, (uint8_t)(from_level - LEVEL_ANGLE_SPAN));
  CHARGE(28 + 84 + 28 + 56 + 56);
  if (from_level > LEVEL_ANGLE_SPAN) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t left_right = (uint16_t)(pad_state_bytes_held_read(pad1_state) & PAD_LEFT_RIGHT);
  c->d[1] = left_right;
  m68k_flags_logic16(c, left_right);
  CHARGE(56 + 84 + 56);
  if (left_right != 0) {
    CHARGE(70);
  } else {
    uint8_t launch_flags = player_object_layout_launch_flags_read(player);
    c->z = (uint8_t)((launch_flags & LAUNCH_HOLDS_FACING) == 0);
    CHARGE(56 + 112);
    if (launch_flags & LAUNCH_HOLDS_FACING) {
      CHARGE(70);
    } else {
      uint8_t motion_flags = player_object_layout_motion_flags_read(player);
      c->z = (uint8_t)((motion_flags & FACING_LEFT) == 0);
      player_object_layout_motion_flags_write(player, (uint8_t)(motion_flags & ~FACING_LEFT));
      m68k_flags_cmp8(c, HALF_TURN, angle, (uint8_t)(angle - HALF_TURN));
      CHARGE(56 + 140 + 56);
      if (angle < HALF_TURN) {
        CHARGE(70);
      } else {
        uint8_t cleared = player_object_layout_motion_flags_read(player);
        c->z = (uint8_t)((cleared & FACING_LEFT) == 0);
        player_object_layout_motion_flags_write(player, (uint8_t)(cleared | FACING_LEFT));
        CHARGE(56 + 140);
      }
    }
  }
  SYNC(0x01565A);
  angle = (uint8_t)c->d[0];
  c->a[1] = aim_angle_speed_limit_table;
  uint16_t limit_offset = angle_sector_offset(angle);
  c->d[1] = with_low_word(c->d[1], limit_offset);
  uint16_t limit = rd16(aim_angle_speed_limit_table + limit_offset);
  level_scroll_delta_write(limit);
  m68k_flags_move16(c, limit);
  c->x = 0;
  CHARGE(84 + 28 + 98 + 28 + 154);
  SYNC(0x01566C);
  player = c->a[0];
  angle = (uint8_t)c->d[0];
  uint16_t step_offset = angle_sector_offset(angle);
  c->d[0] = with_low_word(c->d[0], step_offset);
  c->a[1] = aim_angle_speed_step_table;
  uint16_t step = rd16(aim_angle_speed_step_table + step_offset);
  c->d[2] = step;
  uint16_t speed = player_object_layout_ground_speed_read(player);
  limit = level_scroll_delta_read();
  c->d[0] = with_low_word(c->d[0], limit);
  uint16_t new_speed = (uint16_t)(speed + step);
  m68k_flags_add16(c, step, speed, new_speed);
  CHARGE(28 + 56 + 98 + 28 + 84 + 98 + 84 + 84 + 28);
  if ((int16_t)new_speed < 0) {
    uint16_t negative_limit = (uint16_t)-limit;
    c->d[0] = with_low_word(c->d[0], negative_limit);
    m68k_flags_sub16(c, limit, 0, negative_limit);
    m68k_flags_cmp16(c, negative_limit, new_speed, (uint16_t)(new_speed - negative_limit));
    CHARGE(70 + 28 + 28);
    if ((int16_t)new_speed >= (int16_t)negative_limit) {
      CHARGE(70);
    } else {
      new_speed = negative_limit;
      CHARGE(56 + 28);
    }
  } else {
    m68k_flags_cmp16(c, limit, new_speed, (uint16_t)(new_speed - limit));
    CHARGE(56 + 28);
    if ((int16_t)new_speed <= (int16_t)limit) {
      CHARGE(70);
    } else {
      new_speed = limit;
      CHARGE(56 + 28);
    }
  }
  c->d[1] = with_low_word(c->d[1], new_speed);
  player_object_layout_ground_speed_write(player, new_speed);
  m68k_flags_move16(c, new_speed);
  CHARGE(84 + 112);
  m68k_rts(c);
}
