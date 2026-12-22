#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FRAME_PHASE_MASK 7

void hand_043BCC(struct cpu *c)
{
  SYNC(0x043BCC);

  uint32_t object = c->a[0];
  uint16_t phase = frame_counter_read() & FRAME_PHASE_MASK;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | phase;
  object_slot_facing_write(object, rd8(frame_phase_facing_table + phase));
  uint8_t substate = rd8(frame_phase_substate_table + phase);
  level_object_substate_write(object, substate);
  m68k_flags_move8(c, substate);

  CHARGE(84 + 56 + 154 + 154 + 112);
  m68k_rts(c);
}
