#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STOPPED_STATE 8

void hand_034802(struct cpu *c)
{
  SYNC(0x034802);

  uint32_t object = c->a[0];
  uint32_t next = (uint32_t)(int32_t)(int16_t)object_slot_next_read(object);
  uint8_t next_active = rd8(next + chain_object_layout_active);
  c->a[1] = next;

  if (next_active != 0) {
    m68k_flags_logic8(c, next_active);
    CHARGE(70 + 84 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  chain_object_layout_active_write(object, 0);
  level_object_state_write(object, STOPPED_STATE);
  m68k_flags_move8(c, STOPPED_STATE);

  CHARGE(70 + 84 + 84 + 56 + 112 + 112 + 112);
  m68k_rts(c);
}
