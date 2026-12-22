#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTERED_STATE 8

void hand_010366(struct cpu *c)
{
  SYNC(0x010366);

  uint32_t object = c->a[0];
  level_object_state_write(object, ENTERED_STATE);
  uint16_t reload = object_slot_countdown_reload_read(object);
  object_slot_countdown_write(object, reload);
  m68k_flags_move16(c, reload);

  CHARGE(70 + 112 + 140 + 112);
  m68k_rts(c);
}
