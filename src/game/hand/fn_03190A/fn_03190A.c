#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED_BIT 0x01

void hand_03190A(struct cpu *c)
{
  SYNC(0x03190A);

  uint32_t object = c->a[0];
  uint8_t frame_index = object_slot_frame_index_read(object);
  uint16_t entry = (uint16_t)(frame_index * 2);
  c->d[0] = entry;
  m68k_flags_add16(c, frame_index, frame_index, entry);

  uint16_t velocity_x = rd16(hop_velocity_x_table + entry);
  object_slot_velocity_x_write(object, velocity_x);
  if (velocity_x != 0) {
    CHARGE(28 + 84 + 28 + 154 + 70);
  } else {
    level_object_y_write(object, hop_object_rest_y_read(object));
    CHARGE(28 + 84 + 28 + 154 + 56 + 140);
  }
  uint16_t velocity_y = rd16(hop_velocity_y_table + entry);
  object_slot_velocity_y_write(object, velocity_y);
  m68k_flags_move16(c, velocity_y);

  uint8_t direction_flags = hop_object_direction_flags_read(object);
  c->z = (uint8_t)((direction_flags & MIRRORED_BIT) == 0);
  if (direction_flags & MIRRORED_BIT) {
    uint16_t mirrored = (uint16_t)(0 - velocity_x);
    object_slot_velocity_x_write(object, mirrored);
    m68k_flags_sub16(c, velocity_x, 0, mirrored);
    CHARGE(154 + 112 + 56 + 112 + 112);
  } else {
    CHARGE(154 + 112 + 70 + 112);
  }
  m68k_rts(c);
}
