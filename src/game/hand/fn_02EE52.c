#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_02EE52(struct cpu *c)
{
  SYNC(0x02EE52);

  uint8_t state = (uint8_t)c->d[0];
  uint32_t right_part = (uint32_t)(int32_t)(int16_t)side_part_right_object_read();
  wr8(right_part + object_slot_state, state);
  /* Read only now: the store above may itself land on the left pointer. */
  uint32_t left_part = (uint32_t)(int32_t)(int16_t)side_part_left_object_read();
  wr8(left_part + object_slot_state, state);
  c->a[4] = right_part;
  c->a[5] = left_part;
  m68k_flags_move8(c, state);

  CHARGE(84 + 84 + 84 + 84 + 112);
  m68k_rts(c);
}
