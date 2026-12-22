#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CYCLE_STEPS_MASK 0x0007
#define TABLE_ENTRY_BYTES 4

void hand_013D04(struct cpu *c)
{
  SYNC(0x013D04);

  c->a[0] = (uint32_t)(int16_t)palette_buffer;
  uint16_t step = (uint16_t)((tile_anim_step_x_read() + 1u) & CYCLE_STEPS_MASK);
  tile_anim_step_x_write(step);

  uint16_t entry_offset = (uint16_t)(step * TABLE_ENTRY_BYTES);
  uint32_t colours = rd32(palette_cycle_colour_pair_table + entry_offset);
  wr32(c->a[0] + palette_buffer_layout_line0_colours_11_12, colours);

  c->d[0] = (c->d[0] & 0xFFFF0000u) | entry_offset;
  /* X comes from the asl.w, whose last bit out is always 0 for a step below 8. */
  c->x = 0;
  m68k_flags_move32(c, colours);

  CHARGE(56 + 84 + 28 + 56 + 84 + 70 + 210 + 112);
  m68k_rts(c);
}
