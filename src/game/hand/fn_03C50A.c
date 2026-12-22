#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TOP_LIMIT (-0x30)
#define CLAMPED_STATE 4

void hand_03C50A(struct cpu *c)
{
  SYNC(0x03C50A);

  uint32_t object = c->a[0];
  uint16_t limit = (uint16_t)TOP_LIMIT;
  uint16_t y = level_object_y_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | limit;

  if ((int16_t)y > TOP_LIMIT) {
    m68k_flags_cmp16(c, y, limit, (uint16_t)(limit - y));
    CHARGE(56 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  level_object_y_write(object, limit);
  level_object_state_write(object, CLAMPED_STATE);
  /* The new return address makes the rts draw the object and skip the rest of the caller. */
  wr32(c->a[7], object_draw_list_add_jump_03c56a_addr);
  m68k_flags_move32(c, object_draw_list_add_jump_03c56a_addr);

  CHARGE(56 + 84 + 56 + 84 + 112 + 140 + 112);
  m68k_rts(c);
}
