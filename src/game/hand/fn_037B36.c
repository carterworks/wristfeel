#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FOLLOWER_ROUTINE_STEP 8
#define MIRRORED 1
#define BOTH_SIGNALS 0x0101

void hand_037B36(struct cpu *c)
{
  SYNC(0x037B36);

  uint32_t leader = c->a[0];
  uint16_t leader_routine = rd16(leader + object_slot_routine);
  uint16_t follower_routine = (uint16_t)(leader_routine + FOLLOWER_ROUTINE_STEP);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | follower_routine;

  /* movea.w: the link words become sign-extended addresses. */
  uint32_t first = (uint32_t)(int32_t)(int16_t)rd16(leader + object_slot_next);
  wr16(first + object_slot_routine, follower_routine);
  wr16(first + follower_object_leader, (uint16_t)leader);
  wr16(first + follower_object_offset_negate, 0);
  wr16(first + object_slot_signal_flags, BOTH_SIGNALS);

  uint32_t second = (uint32_t)(int32_t)(int16_t)rd16(first + object_slot_next);
  wr16(second + object_slot_routine, follower_routine);
  wr16(second + follower_object_leader, (uint16_t)leader);
  wr16(second + follower_object_offset_negate, MIRRORED);
  wr16(second + object_slot_signal_flags, BOTH_SIGNALS);
  c->a[1] = second;

  /* X comes from the addq; the moves after it leave X alone. */
  m68k_flags_add16(c, FOLLOWER_ROUTINE_STEP, leader_routine, follower_routine);
  m68k_flags_move16(c, BOTH_SIGNALS);
  CHARGE(56 + 28 + 84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 112);
  m68k_rts(c);
}
