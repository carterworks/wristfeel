#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PART_ROUTINE 0x32C
#define PART_FRAME 1
#define UPPER_PART_DROP 0x1A
#define LOWER_PART_DROP 0x3B
#define UPPER_PART_REACH 0x10

void hand_04D428(struct cpu *c)
{
  SYNC(0x04D428);
  uint32_t parent = c->a[0];
  uint32_t part = c->a[1];
  object_slot_routine_write(part, PART_ROUTINE);
  routine_328_object_part_index_write(part, (uint8_t)c->d[0]);
  routine_328_object_contact_word_write(part, routine_328_object_contact_word_read(parent));
  object_slot_tile_base_write(part, object_slot_tile_base_read(parent));
  object_slot_frame_write(part, PART_FRAME);
  level_object_x_write(part, level_object_x_read(parent));
  uint16_t y = level_object_y_read(parent);
  level_object_y_write(part, y);
  m68k_flags_move16(c, y);
  CHARGE(84 + 84 + 140 + 140 + 112 + 140 + 140);
  SYNC(0x04D44E);

  parent = c->a[0];
  part = c->a[1];
  routine_328_object_x_max_write(part, level_object_x_read(parent));
  routine_328_object_x_min_write(part, level_object_x_read(parent));
  uint16_t part_index = (uint16_t)c->d[0];
  m68k_flags_logic16(c, part_index);
  uint16_t part_y = level_object_y_read(part);
  if (part_index != 0) {
    uint16_t lowered_y = (uint16_t)(part_y + LOWER_PART_DROP);
    level_object_y_write(part, lowered_y);
    m68k_flags_add16(c, LOWER_PART_DROP, part_y, lowered_y);
    CHARGE(140 + 140 + 28 + 56 + 140 + 112);
    m68k_rts(c);
    return;
  }
  c->d[0] = (c->d[0] & 0xFFFF0000u) | UPPER_PART_REACH;
  uint16_t lowered_y = (uint16_t)(part_y + UPPER_PART_DROP);
  level_object_y_write(part, lowered_y);
  m68k_flags_add16(c, UPPER_PART_DROP, part_y, lowered_y);
  uint16_t x_max = routine_328_object_x_max_read(part);
  uint16_t widened_max = (uint16_t)(x_max + UPPER_PART_REACH);
  routine_328_object_x_max_write(part, widened_max);
  m68k_flags_add16(c, UPPER_PART_REACH, x_max, widened_max);
  uint16_t x_min = routine_328_object_x_min_read(part);
  uint16_t widened_min = (uint16_t)(x_min - UPPER_PART_REACH);
  routine_328_object_x_min_write(part, widened_min);
  m68k_flags_sub16(c, UPPER_PART_REACH, x_min, widened_min);
  CHARGE(140 + 140 + 28 + 70 + 56 + 140 + 112 + 112 + 112);
  m68k_rts(c);
}
