#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LEFT_EDGE_X 0x80
#define COLUMN_SHIFT 4
#define COLUMN_BIAS 5
#define FRAME_JITTER_MASK 0x7
#define POSITION_COUNT_MASK 0xF

void hand_03F498(struct cpu *c)
{
  SYNC(0x03F498);

  uint32_t object = c->a[0];
  uint16_t column =
      (uint16_t)((uint16_t)(level_object_x_read(object) - LEFT_EDGE_X) >> COLUMN_SHIFT);
  uint16_t jitter = (uint16_t)(frame_counter_read() & FRAME_JITTER_MASK);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | jitter;
  uint16_t choice = (uint16_t)((column + COLUMN_BIAS + jitter) & POSITION_COUNT_MASK);
  uint16_t entry_offset = (uint16_t)(choice * position_pair_size);
  c->d[2] = (c->d[2] & 0xFFFF0000u) | entry_offset;
  m68k_flags_logic16(c, entry_offset);
  /* lsl.w #2 of a 4-bit value shifts out only zero bits, so X is clear. */
  c->x = 0;
  uint32_t entry = routine_570_position_table + entry_offset;
  c->a[2] = entry;
  CHARGE(84 + 56 + 42 + 56 + 28 + 84 + 56 + 28 + 56 + 42 + 28 + 84);

  SYNC(0x03F4B8);
  wr16(object_03f0_x_fixed, position_pair_x_read(entry));
  wr16(object_03f0_y_fixed, position_pair_y_read(entry));
  level_object_x_write(object, position_pair_x_read(entry));
  uint16_t y = position_pair_y_read(entry);
  level_object_y_write(object, y);
  m68k_flags_move16(c, y);
  CHARGE(140 + 140 + 140 + 140 + 112);
  m68k_rts(c);
}
