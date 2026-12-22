#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0489F0(struct cpu *c)
{
  SYNC(0x0489F0);

  uint32_t object = c->a[0];
  uint32_t pair = object_size_pair_table + (uint32_t)(int32_t)(int16_t)c->d[0];
  object_slot_size_b_write(object, rd16(pair));
  pair += 2;
  uint16_t size_a = rd16(pair);
  object_slot_size_a_write(object, size_a);
  c->a[2] = pair;
  m68k_flags_move16(c, size_a);

  CHARGE(84 + 56 + 112 + 112 + 112);
  m68k_rts(c);
}
