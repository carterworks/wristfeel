#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_SUBSTATE 4

void hand_02DED0(struct cpu *c)
{
  SYNC(0x02DED0);

  uint32_t object = c->a[0];
  uint32_t row = c->a[2];
  object_slot_velocity_x_write(object, handler_with_arguments_row_argument_a_read(row));
  object_slot_velocity_y_write(object, handler_with_arguments_row_argument_b_read(row));
  level_object_substate_write(object, NEXT_SUBSTATE);
  m68k_flags_move8(c, NEXT_SUBSTATE);

  CHARGE(140 + 140 + 112 + 112);
  m68k_rts(c);
}
