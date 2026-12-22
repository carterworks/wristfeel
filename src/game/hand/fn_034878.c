#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FOLLOWER_ROUTINE 0x04EC
#define FOLLOWER_SIGNALS 0x0101

void hand_034878(struct cpu *c)
{
  SYNC(0x034878);

  uint32_t leader = c->a[0];
  uint32_t follower = c->a[1];
  object_slot_routine_write(follower, FOLLOWER_ROUTINE);
  object_slot_sprite_record_write(follower, object_slot_next_read(leader));
  level_object_substate_write(follower, (uint8_t)c->d[7]);
  object_slot_signal_flags_write(follower, FOLLOWER_SIGNALS);
  m68k_flags_move16(c, FOLLOWER_SIGNALS);

  CHARGE(84 + 140 + 84 + 112 + 112);
  m68k_rts(c);
}
