#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LATCHED_GRAB 0x0D
#define RELEASED_STATE 0x24

void hand_01E310(struct cpu *c)
{
  SYNC(0x01E310);

  uint32_t player = c->a[0];
  uint8_t grab_kind = player_object_layout_grab_kind_read(player);
  if (grab_kind != LATCHED_GRAB) {
    m68k_flags_cmp8(c, LATCHED_GRAB, grab_kind, (uint8_t)(grab_kind - LATCHED_GRAB));
    CHARGE(112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  /* movea.w of a short address: the register holds it sign-extended. */
  uint32_t held_flags = (uint32_t)(int32_t)(int16_t)routine_11c_held_flags;
  uint32_t held = (uint32_t)(int32_t)(int16_t)player_object_layout_held_object_read(player);
  uint8_t index = routine_11c_object_slot_index_read(held);
  wr8(held_flags + index, 0);
  wr8(held + object_slot_state, RELEASED_STATE);

  c->a[1] = held;
  c->a[2] = held_flags;
  c->d[0] = index;
  m68k_flags_move8(c, RELEASED_STATE);
  CHARGE(112 + 56 + 56 + 28 + 84 + 84 + 126 + 112 + 112);
  m68k_rts(c);
}
