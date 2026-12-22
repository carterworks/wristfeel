#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define TABLE_ENTRY_BYTES 6

void hand_0357E6(struct cpu *c)
{
  SYNC(0x0357E6);

  uint32_t entry_offset = (uint32_t)rd8(c->a[0] + object_slot_signal_flags) * TABLE_ENTRY_BYTES;
  c->d[0] = entry_offset;
  c->a[2] = palette_line1_colour_12_14_table + entry_offset;
  c->a[3] = (uint32_t)(int16_t)(palette_buffer + palette_buffer_layout_line1_colours_12_13);

  wr32(c->a[3], rd32(c->a[2]));
  c->a[2] += 4;
  c->a[3] += 4;
  uint16_t colour14 = rd16(c->a[2]);
  wr16(c->a[3], colour14);

  m68k_flags_move16(c, colour14);

  /* muls.w #6 takes 4 cycles beyond its base: 6 has two 0/1 transitions. */
  CHARGE(28 + 84 + 294 + 28 + 84 + 56 + 140 + 84 + 112);
  m68k_rts(c);
}
