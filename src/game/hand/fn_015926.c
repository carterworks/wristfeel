#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANGLE_ROUNDING 0x10
#define ANGLE_TO_DIRECTION_SHIFT 5
#define AIRBORNE_BIT 0x02
#define MIRROR_BIT 0x80
#define FACING_BIT 0x01

static void set_bit(struct cpu *c, uint32_t address, uint8_t mask)
{
  uint8_t old = rd8(address);
  wr8(address, (uint8_t)(old | mask));
  c->z = (uint8_t)((old & mask) == 0);
}

static void clear_bit(struct cpu *c, uint32_t address, uint8_t mask)
{
  uint8_t old = rd8(address);
  wr8(address, (uint8_t)(old & ~mask));
  c->z = (uint8_t)((old & mask) == 0);
}

void hand_015926(struct cpu *c)
{
  SYNC(0x015926);

  uint32_t player = c->a[0];
  uint8_t rounded_angle = (uint8_t)(player_object_layout_move_angle_read(player) + ANGLE_ROUNDING);
  uint16_t direction = (uint16_t)(rounded_angle >> ANGLE_TO_DIRECTION_SHIFT);
  uint16_t entry_offset = (uint16_t)(direction + direction);
  c->d[0] = entry_offset;
  m68k_flags_add16(c, direction, direction, entry_offset);
  uint8_t motion_flags = player_object_layout_motion_flags_read(player);
  c->z = (uint8_t)((motion_flags & AIRBORNE_BIT) == 0);
  CHARGE(28 + 84 + 56 + 112 + 28 + 84 + 112);
  if (motion_flags & AIRBORNE_BIT) {
    c->a[1] = player_air_animation_by_move_angle_table;
    CHARGE(56 + 84);
  } else {
    c->a[1] = player_animation_by_move_angle_table;
    CHARGE(70);
  }

  SYNC(0x015948);

  uint32_t pair_cursor = c->a[1] + entry_offset;
  uint8_t animation = rd8(pair_cursor);
  player_object_layout_animation_id_write(player, animation);
  pair_cursor++;
  uint8_t facing = rd8(pair_cursor);
  c->d[1] = facing;
  m68k_flags_move8(c, facing);
  CHARGE(28 + 98 + 84 + 98);
  if (facing == 0) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  if ((int8_t)facing < 0) {
    set_bit(c, player + object_slot_flags, MIRROR_BIT);
    set_bit(c, player + player_object_layout_motion_flags, FACING_BIT);
    CHARGE(84 + 70 + 140 + 140 + 112);
  } else {
    clear_bit(c, player + object_slot_flags, MIRROR_BIT);
    clear_bit(c, player + player_object_layout_motion_flags, FACING_BIT);
    CHARGE(84 + 56 + 140 + 140 + 70 + 112);
  }
  m68k_rts(c);
}
