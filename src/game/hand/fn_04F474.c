#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t copy_long(struct cpu *c)
{
  uint32_t colours = rd32(c->a[1]);
  wr32(c->a[2], colours);
  c->a[1] += 4;
  c->a[2] += 4;
  return colours;
}

void hand_04F474(struct cpu *c)
{
  SYNC(0x04F474);

  /* lea of an absolute short address sign-extends it, so a2 carries the high byte. */
  c->a[2] =
      (uint32_t)(int32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colours_12_13);
  uint8_t effect_step = rd8(effect_step_bytes);
  uint8_t entry_offset = rd8(palette_line3_colour_12_15_offset_table + effect_step);
  c->d[0] = entry_offset;
  c->a[1] = palette_line3_colour_12_15_table + (uint32_t)(int32_t)(int16_t)entry_offset;

  copy_long(c);
  m68k_flags_move32(c, copy_long(c));
  CHARGE(84 + 56 + 28 + 84 + 98 + 56 + 140 + 140 + 112);
  m68k_rts(c);
}
