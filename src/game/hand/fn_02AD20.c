#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_SIDE_STATE 1
#define SECOND_SIDE_STATE 2

void hand_02AD20(struct cpu *c)
{
  SYNC(0x02AD20);

  uint32_t object = c->a[0];
  uint16_t delay = object_slot_delay_frames_read(object);
  uint16_t remaining = (uint16_t)(delay - 1);
  object_slot_delay_frames_write(object, remaining);
  if (remaining != 0) {
    m68k_flags_sub16(c, 1, delay, remaining);
    CHARGE(70 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  wr8(object + object_slot_state, FIRST_SIDE_STATE);
  uint8_t side_choice = routine_5b8_side_choice_read();
  if (side_choice == 0) {
    m68k_flags_logic8(c, side_choice);
    CHARGE(70 + 112 + 56 + 112 + 84 + 70 + 112);
  } else {
    wr8(object + object_slot_state, SECOND_SIDE_STATE);
    m68k_flags_move8(c, SECOND_SIDE_STATE);
    CHARGE(70 + 112 + 56 + 112 + 84 + 56 + 112 + 112);
  }
  /* X survives from the delay subq, which reached zero without a borrow. */
  c->x = 0;
  m68k_rts(c);
}
