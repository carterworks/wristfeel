#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COLOUR_ROW_SHIFT 4
#define COLOURS_PER_ROW_MASK 7

void hand_03CD2A(struct cpu *c)
{
  SYNC(0x03CD2A);

  uint8_t health = rd8(c->a[0] + routine_5d8_object_health);
  uint8_t delay = rd8(colour_cycle_delay_by_health_table + health);
  c->d[1] = delay;
  uint16_t row_offset = (uint16_t)(health << COLOUR_ROW_SHIFT);
  c->a[2] = colour_cycle_rows_by_health_table + row_offset;

  uint8_t previous_count = colour_cycle_delay_count_read();
  uint8_t count = (uint8_t)(previous_count + 1);
  colour_cycle_delay_count_write(count);
  c->d[0] = count;
  /* X comes from the addq; the move and the cmp after it leave X alone. */
  m68k_flags_add8(c, 1, previous_count, count);
  m68k_flags_cmp8(c, delay, count, (uint8_t)(count - delay));
  CHARGE(28 + 28 + 84 + 98 + 42 + 56 + 84 + 28 + 112 + 84 + 28);
  if ((int8_t)count <= (int8_t)delay) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }
  CHARGE(56);

  SYNC(0x03CD4A);

  colour_cycle_delay_count_write(0);
  uint16_t index = colour_cycle_index_read();
  colour_cycle_index_write((uint16_t)((index + 1) & COLOURS_PER_ROW_MASK));
  uint16_t word_offset = (uint16_t)(index + index);
  c->d[0] = word_offset;
  c->a[2] += (uint32_t)(int32_t)(int16_t)word_offset;
  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[3] = (uint32_t)(int32_t)(int16_t)(palette_buffer + palette_buffer_layout_line3_colour11);
  uint16_t colour = rd16(c->a[2]);
  wr16(c->a[3], colour);
  /* X comes from the add.w d0,d0; the move after it leaves X alone. */
  m68k_flags_add16(c, index, index, word_offset);
  m68k_flags_move16(c, colour);
  CHARGE(112 + 84 + 112 + 140 + 28 + 56 + 56 + 84 + 112);
  m68k_rts(c);
}
