#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_04245C(struct cpu *c)
{
  SYNC(0x04245C);

  uint32_t object = c->a[0];
  uint32_t entry_offset = (uint32_t)rd8(object + object_slot_mapping) * 4;
  c->d[0] = entry_offset;
  c->a[1] += entry_offset;

  object_slot_size_b_write(object, rd16(c->a[1]));
  c->a[1] += 2;
  /* Read after the write above: the table may overlap the object, and the original reads the second word last. */
  uint16_t size_a = rd16(c->a[1]);
  object_slot_size_a_write(object, size_a);

  m68k_flags_move16(c, size_a);
  /* X comes from the second add.w d0,d0, which never carries: the byte times 4 stays below 0x400. */
  c->x = 0;

  CHARGE(28 + 84 + 28 + 28 + 56 + 112 + 112 + 112);
  m68k_rts(c);
}
