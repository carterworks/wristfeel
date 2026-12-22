#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define OFFSET_X 0x0C
#define OFFSET_Y 0x14

void hand_03CCC6(struct cpu *c)
{
  SYNC(0x03CCC6);

  uint32_t object = c->a[0];
  uint16_t pair_x = position_words_layout_x_read(object_pair_position);
  uint16_t x = (uint16_t)(pair_x - OFFSET_X);
  level_object_x_write(object, x);
  uint16_t pair_y = position_words_layout_y_read(object_pair_position);
  uint16_t y = (uint16_t)(pair_y - OFFSET_Y);
  level_object_y_write(object, y);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | y;
  m68k_flags_move16(c, y);
  /* X keeps the borrow of the y offset: the store after it leaves X alone. */
  c->x = (uint8_t)(pair_y < OFFSET_Y);

  CHARGE(84 + 56 + 84 + 84 + 56 + 84 + 112);
  m68k_rts(c);
}
