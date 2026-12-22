#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RELEASED_STATE 0x1C
#define STATUS_INTERACTING_BIT 0x01
#define FACING_BIT 0x01
#define MIRROR_BIT 0x80
#define ONE_REPEAT 1

void hand_0417C4(struct cpu *c)
{
  SYNC(0x0417C4);

  uint32_t player = c->a[1];
  player_object_layout_interaction_mode_write(player, 0);
  grab_search_active_write(0);
  player_object_layout_state_write(player, RELEASED_STATE);
  player_object_layout_status_write(
      c->a[0], (uint8_t)(player_object_layout_status_read(c->a[0]) & ~STATUS_INTERACTING_BIT));
  action_repeat_count_write(ONE_REPEAT);
  object_slot_facing_write(player, (uint8_t)(object_slot_facing_read(player) & ~FACING_BIT));
  uint8_t flags = object_slot_flags_read(player);
  object_slot_flags_write(player, (uint8_t)(flags ^ (flags & MIRROR_BIT)));

  m68k_flags_move8(c, ONE_REPEAT);
  /* Z is the bit test of the last bclr, made before the mirror bit is cleared. */
  c->z = (uint8_t)((flags & MIRROR_BIT) == 0);
  CHARGE(70 + 112 + 140 + 112 + 140 + 140 + 140 + 140 + 112);
  m68k_rts(c);
}
