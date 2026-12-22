#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAUNCH_KINDS 3
#define LAUNCH_ROW_SHIFT 5
#define ANGLE_ROUNDING 0x10
#define DIRECTION_SHIFT 5
#define FACING_BIT 0x01

static uint32_t sign_extend_word(uint16_t value) { return (uint32_t)(int32_t)(int16_t)value; }

static uint16_t quadruple(struct cpu *c, uint16_t value)
{
  uint16_t doubled = (uint16_t)(value + value);
  uint16_t quadrupled = (uint16_t)(doubled + doubled);
  m68k_flags_add16(c, doubled, doubled, quadrupled);
  return quadrupled;
}

void hand_017ECA(struct cpu *c)
{
  SYNC(0x017ECA);
  uint32_t player = c->a[0];
  uint8_t kind = (uint8_t)c->d[5];
  m68k_flags_cmp8(c, LAUNCH_KINDS, kind, (uint8_t)(kind - LAUNCH_KINDS));
  if (kind < LAUNCH_KINDS) {
    uint16_t row_offset = (uint16_t)((uint16_t)c->d[5] << LAUNCH_ROW_SHIFT);
    uint32_t row = player_launch_velocity_table + sign_extend_word(row_offset);
    c->a[1] = row;
    uint8_t rounded_angle =
        (uint8_t)(player_object_layout_move_angle_read(player) + ANGLE_ROUNDING);
    uint16_t direction = (uint16_t)(rounded_angle >> DIRECTION_SHIFT);
    uint16_t pair_offset = quadruple(c, direction);
    uint32_t pair = row + sign_extend_word(pair_offset);
    uint16_t velocity_x = velocity_pair_x_read(pair);
    uint16_t velocity_y = velocity_pair_y_read(pair);
    uint32_t velocity = ((uint32_t)velocity_x << 16) | velocity_y;
    c->d[5] = velocity;
    object_slot_velocity_x_write(player, velocity_x);
    object_slot_velocity_y_write(player, velocity_y);
    m68k_flags_move32(c, velocity);
    CHARGE(56 + 56 + 84 + 42 + 70 + 56 + 28 + 84 + 56 + 42 + 70 + 28 + 28 + 126 + 112 + 112);
    m68k_rts(c);
    return;
  }

  c->a[1] = player_fixed_velocity_table;
  uint16_t fixed_index = (uint16_t)((uint16_t)c->d[5] - LAUNCH_KINDS);
  uint16_t pair_offset = quadruple(c, fixed_index);
  c->d[5] = (c->d[5] & 0xFFFF0000u) | pair_offset;
  uint32_t pair = player_fixed_velocity_table + sign_extend_word(pair_offset);
  uint16_t velocity_x = velocity_pair_x_read(pair);
  uint16_t velocity_y = velocity_pair_y_read(pair);
  CHARGE(56 + 70 + 84 + 28 + 28 + 28 + 98 + 98 + 112);
  if (player_object_layout_motion_flags_read(player) & FACING_BIT) {
    uint16_t mirrored = (uint16_t)-velocity_x;
    m68k_flags_sub16(c, velocity_x, 0, mirrored);
    velocity_x = mirrored;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }
  c->d[1] = (c->d[1] & 0xFFFF0000u) | velocity_x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | velocity_y;
  object_slot_velocity_x_write(player, velocity_x);
  object_slot_velocity_y_write(player, velocity_y);
  m68k_flags_move16(c, velocity_y);
  CHARGE(84 + 84 + 112);
  m68k_rts(c);
}
