#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define JUMP_VELOCITY_Y 0xF800
#define SPEED_INDEX_MASK 0x07

void hand_0239A8(struct cpu *c)
{
  SYNC(0x0239A8);

  uint32_t object = c->a[0];
  object_slot_velocity_y_write(object, JUMP_VELOCITY_Y);
  uint32_t player = (uint32_t)(int16_t)player_object;
  c->a[1] = player;
  uint16_t offset = (uint16_t)(player_object_layout_x_read(player) - level_object_x_read(object));
  uint16_t scaled_offset = (uint16_t)(offset << 2);

  uint16_t speed_index =
      (uint16_t)(rd8(random_value + random_value_layout_high_word_low_byte) & SPEED_INDEX_MASK);
  uint16_t speed = rd16(jump_toward_player_speed_table + (uint32_t)(speed_index + speed_index));
  int clocks = 0;
  clocks += 112 + 56 + 84 + 84 + 70 + 84 + 56 + 28 + 98 + 28;
  if ((int16_t)scaled_offset < 0) {
    speed = (uint16_t)(0 - speed);
    clocks += 56 + 28;
  } else {
    clocks += 70;
  }

  uint16_t sum = (uint16_t)(scaled_offset + speed);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | sum;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | speed;
  /* X is the carry out of the final add.w d1,d0. */
  c->x = ((uint32_t)scaled_offset + speed) >> 16;
  object_slot_velocity_x_write(object, speed);
  m68k_flags_move16(c, speed);
  clocks += 28 + 84 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
