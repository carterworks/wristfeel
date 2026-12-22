#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTRY_OFFSET_MASK 0x78

void hand_03A6FA(struct cpu *c)
{
  SYNC(0x03A6FA);

  uint32_t entry_offset = rd8(c->a[0] + object_slot_signal_flags) & ENTRY_OFFSET_MASK;
  c->d[0] = entry_offset;
  c->a[2] = palette_line3_colour_3_6_table + entry_offset;
  c->a[3] = (uint32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colours_3_4);

  wr32(c->a[3], rd32(c->a[2]));
  c->a[2] += 4;
  c->a[3] += 4;
  uint32_t colours_5_6 = rd32(c->a[2]);
  wr32(c->a[3], colours_5_6);

  m68k_flags_move32(c, colours_5_6);

  CHARGE(28 + 84 + 56 + 84 + 56 + 140 + 140 + 112);
  m68k_rts(c);
}
