#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ENTRY_BYTES 10

void hand_02DAD8(struct cpu *c)
{
  SYNC(0x02DAD8);

  uint8_t choice =
      rd8(palette_line3_colour_3_7_choice_table + rd8(c->a[0] + object_slot_signal_flags));
  uint32_t entry_offset = (uint32_t)choice * ENTRY_BYTES;
  c->d[0] = entry_offset;
  m68k_flags_move32(c, entry_offset);
  /* muls.w #10 takes 4 cycles beyond its base: 10 with a 0 appended has four 0/1 transitions. */
  CHARGE(28 + 84 + 98 + 294 + 56);

  SYNC(0x02DAE6);

  uint32_t entry = palette_line3_colour_3_7_table + entry_offset;
  uint32_t colours = (uint32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colours_3_4);
  uint32_t colours_3_4 = rd32(entry);
  wr32(colours, colours_3_4);
  entry += 4;
  colours += 4;
  uint32_t colours_5_6 = rd32(entry);
  wr32(colours, colours_5_6);
  entry += 4;
  colours += 4;
  uint16_t colour7 = rd16(entry);
  wr16(colours, colour7);
  c->a[2] = entry + 2;
  c->a[3] = colours + 2;
  m68k_flags_move16(c, colour7);

  CHARGE(84 + 56 + 140 + 140 + 84 + 112);
  m68k_rts(c);
}
