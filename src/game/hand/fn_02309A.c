#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ROW_SIZE 4

void hand_02309A(struct cpu *c)
{
  SYNC(0x02309A);

  uint8_t index = routine_1f0_pattern_index_read();
  uint16_t row_offset = (uint16_t)(index * ROW_SIZE);
  uint32_t row = routine_1f0_counter_pair_table + row_offset;
  uint16_t first = rd16(row + counter_pair_row_counter_0);
  gameplay_shared_counter_0_write(first);
  uint16_t second = rd16(row + counter_pair_row_counter_1);
  gameplay_shared_counter_1_write(second);

  c->d[1] = row_offset;
  c->a[2] = row;
  m68k_flags_move16(c, second);
  /* X survives from doubling the offset: an index byte times 4 never carries out of 16 bits. */
  c->x = 0;
  CHARGE(28 + 84 + 28 + 28 + 84 + 140 + 140 + 112);
  m68k_rts(c);
}
