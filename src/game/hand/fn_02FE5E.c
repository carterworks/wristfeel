#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRROR_BIT 0x80u

void hand_02FE5E(struct cpu *c)
{
  SYNC(0x02FE5E);

  uint16_t row_offset = (uint16_t)(object_slot_frame_read(c->a[0]) * frame_offset_row_size);
  uint32_t row = side_attached_frame_offset_table + row_offset;
  c->a[2] = row;

  uint16_t dx = (uint16_t)frame_offset_row_dx_read(row);
  CHARGE(28 + 84 + (42 + 28) + 84 + 84 + 112);
  if ((object_slot_flags_read(c->a[0]) & MIRROR_BIT) != 0) {
    dx = (uint16_t)-dx;
    CHARGE(56 + 28);
  } else {
    CHARGE(70);
  }

  uint16_t x = (uint16_t)level_object_x_read(c->a[0]);
  level_object_x_write(c->a[0], (uint16_t)(x + dx));

  uint16_t dy = (uint16_t)frame_offset_row_dy_read(row);
  c->d[0] = (uint32_t)dy;
  uint16_t y = (uint16_t)level_object_y_read(c->a[0]);
  uint16_t new_y = (uint16_t)(y + dy);
  level_object_y_write(c->a[0], new_y);
  m68k_flags_add16(c, dy, y, new_y);

  CHARGE(112 + 84 + 112 + 112);
  m68k_rts(c);
}
