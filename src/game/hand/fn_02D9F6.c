#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02D9F6(struct cpu *c)
{
  SYNC(0x02D9F6);

  uint32_t object = c->a[0];
  c->a[1] = (uint32_t)(int32_t)(int16_t)follower_object_leader_read(object);
  uint16_t leader_x = level_object_x_read(c->a[1]);
  uint16_t leader_y = level_object_y_read(c->a[1]);

  uint8_t frame = object_slot_frame_read(object);
  uint16_t offset_index = (uint16_t)(frame * 2);
  m68k_flags_add16(c, frame, frame, offset_index);
  c->d[0] = offset_index;

  uint16_t y = (uint16_t)(leader_y + rd16(follower_y_offset_by_frame_table + offset_index));
  uint16_t offset_x = rd16(follower_x_offset_by_frame_table + offset_index);
  uint16_t x = (uint16_t)(leader_x + offset_x);
  m68k_flags_add16(c, offset_x, leader_x, x);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | x;
  c->d[2] = (c->d[2] & 0xFFFF0000u) | y;
  level_object_x_write(object, x);
  level_object_y_write(object, y);
  m68k_flags_move16(c, y);

  CHARGE(84 + 84 + 84 + 28 + 84 + 28 + 98 + 98 + 84 + 84 + 112);
  m68k_rts(c);
}
