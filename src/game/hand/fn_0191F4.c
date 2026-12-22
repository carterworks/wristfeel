#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COUNTDOWN_STARTED_BIT 0x80
#define HIDDEN_BIT 0x02
#define END_COUNTDOWN_FRAMES 0x78
#define LEVEL_END_LEAVE 2

void hand_0191F4(struct cpu *c)
{
  SYNC(0x0191F4);

  uint32_t object = c->a[0];
  CHARGE(70 + 140);
  uint8_t substate = level_object_substate_read(object);
  level_object_substate_write(object, (uint8_t)(substate | COUNTDOWN_STARTED_BIT));
  if (substate & COUNTDOWN_STARTED_BIT) {
    CHARGE(70);
  } else {
    level_object_flags_write(object, (uint8_t)(level_object_flags_read(object) | HIDDEN_BIT));
    level_object_end_countdown_write(object, END_COUNTDOWN_FRAMES);
    CHARGE(56 + 140 + 112);
  }

  uint16_t countdown = level_object_end_countdown_read(object);
  uint16_t remaining = (uint16_t)(countdown - 1);
  level_object_end_countdown_write(object, remaining);
  m68k_flags_sub16(c, 1, countdown, remaining);
  CHARGE(112);
  if (remaining != 0) {
    CHARGE(70);
  } else {
    level_end_state_write(LEVEL_END_LEAVE);
    m68k_flags_move8(c, LEVEL_END_LEAVE);
    CHARGE(56 + 140);
  }
  CHARGE(112);
  m68k_rts(c);
}
