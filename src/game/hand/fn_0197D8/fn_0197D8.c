#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DRAG_STEP 8
#define RISE_STEP 8
#define FAST_FALL 0x100
#define MAX_RISE 0xFE00
#define RISE_BLOCKED_BIT 0x08
#define BRAKE_INDEX_SHIFT 8

void hand_0197D8(struct cpu *c)
{
  SYNC(0x0197D8);
  uint32_t player = c->a[0];
  uint16_t velocity_x = object_slot_velocity_x_read(player);
  m68k_flags_logic16(c, velocity_x);
  CHARGE(84);
  if (velocity_x == 0) {
    CHARGE(70);
  } else if ((int16_t)velocity_x > 0) {
    uint16_t slowed = (uint16_t)(velocity_x - DRAG_STEP);
    object_slot_velocity_x_write(player, slowed);
    m68k_flags_sub16(c, DRAG_STEP, velocity_x, slowed);
    CHARGE(56 + 70 + 112);
    if ((int16_t)slowed >= 0) {
      CHARGE(70);
    } else {
      object_slot_velocity_x_write(player, 0);
      m68k_flags_move16(c, 0);
      CHARGE(56 + 112);
    }
  } else {
    uint16_t slowed = (uint16_t)(velocity_x + DRAG_STEP);
    object_slot_velocity_x_write(player, slowed);
    m68k_flags_add16(c, DRAG_STEP, velocity_x, slowed);
    CHARGE(56 + 56 + 112);
    if ((int16_t)slowed < 0) {
      CHARGE(70);
    } else {
      object_slot_velocity_x_write(player, 0);
      m68k_flags_move16(c, 0);
      CHARGE(56 + 112 + 70);
    }
  }
  uint8_t level_flag = player_object_layout_level_flag_read(player);
  c->z = (uint8_t)((level_flag & RISE_BLOCKED_BIT) == 0);
  if (level_flag & RISE_BLOCKED_BIT) {
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(112 + 56);
  SYNC(0x019802);

  player = c->a[0];
  uint16_t velocity_y = object_slot_velocity_y_read(player);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | velocity_y;
  m68k_flags_cmp16(c, FAST_FALL, velocity_y, (uint16_t)(velocity_y - FAST_FALL));
  if ((int16_t)velocity_y > FAST_FALL) {
    uint16_t brake_index = (uint16_t)(velocity_y >> BRAKE_INDEX_SHIFT);
    uint16_t brake_offset = (uint16_t)(brake_index + brake_index);
    m68k_flags_add16(c, brake_index, brake_index, brake_offset);
    c->a[1] = player_fall_brake_table;
    uint16_t brake = rd16(player_fall_brake_table + brake_offset);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | brake;
    uint16_t current = object_slot_velocity_y_read(player);
    uint16_t braked = (uint16_t)(current - brake);
    object_slot_velocity_y_write(player, braked);
    m68k_flags_sub16(c, brake, current, braked);
    CHARGE(84 + 56 + 70 + 42 + 112 + 28 + 84 + 98 + 112 + 112);
    m68k_rts(c);
    return;
  }
  uint16_t risen = (uint16_t)(velocity_y - RISE_STEP);
  object_slot_velocity_y_write(player, risen);
  m68k_flags_sub16(c, RISE_STEP, velocity_y, risen);
  m68k_flags_cmp16(c, MAX_RISE, risen, (uint16_t)(risen - MAX_RISE));
  if ((int16_t)risen > (int16_t)MAX_RISE) {
    CHARGE(84 + 56 + 56 + 112 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }
  object_slot_velocity_y_write(player, MAX_RISE);
  m68k_flags_move16(c, MAX_RISE);
  CHARGE(84 + 56 + 56 + 112 + 112 + 56 + 112 + 112);
  m68k_rts(c);
}
