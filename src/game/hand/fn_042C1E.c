#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RESTART_STATE 4
#define RESTART_COUNTDOWN 0x2B

void hand_042C1E(struct cpu *c)
{
  SYNC(0x042C1E);

  uint32_t object = c->a[0];
  uint16_t countdown = routine_640_object_countdown_read(object);
  uint16_t remaining = (uint16_t)(countdown - 1);
  routine_640_object_countdown_write(object, remaining);
  m68k_flags_sub16(c, 1, countdown, remaining);
  if (!(remaining & 0x8000u)) {
    CHARGE(70 + 112 + 70 + 84);
    m68k_jump_to(c, 0x005324, 0x042C92);
  }

  wr8(object + object_slot_state, RESTART_STATE);
  routine_640_object_countdown_write(object, RESTART_COUNTDOWN);
  object_slot_frame_index_write(object, 0);
  /* X stays from the subq that ran the countdown out. */
  m68k_flags_move8(c, 0);
  CHARGE(70 + 112 + 56 + 112 + 112 + 112 + 84);
  m68k_jump_to(c, 0x005324, 0x042C92);
}
