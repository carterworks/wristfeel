#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BOB_FRAME_MASK 0xFu

static void add_to_y(struct cpu *c, uint16_t dy)
{
  uint16_t y = (uint16_t)level_object_y_read(c->a[0]);
  uint16_t new_y = (uint16_t)(y + dy);
  level_object_y_write(c->a[0], new_y);
  m68k_flags_add16(c, dy, y, new_y);
}

void hand_03B9A8(struct cpu *c)
{
  SYNC(0x03B9A8);

  if (rd8(c->a[0] + linked_part_layout_part_index) == 0) {
    uint16_t dy = (uint16_t)rd16(linked_part_bob_dy);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | dy;
    add_to_y(c, dy);
    CHARGE(84 + 70 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t frame = object_slot_frame_read(c->a[0]);
  uint16_t table_offset = (uint16_t)((frame & BOB_FRAME_MASK) * 2);
  uint16_t dy = (uint16_t)rd16(linked_part_bob_dy_table + table_offset);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | dy;
  add_to_y(c, dy);
  wr16(linked_part_bob_dy, dy);
  m68k_flags_move16(c, dy);
  CHARGE(84 + 56 + 84 + 56 + 28 + 98 + 112 + 84 + 112);
  m68k_rts(c);
}
