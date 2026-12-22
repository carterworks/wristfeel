#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define JUMP_INDEX_MASK 0x1F
#define TABLE_INDEX_SHIFT 4

void hand_0557B8(struct cpu *c)
{
  SYNC(0x0557B8);

  uint32_t object = c->a[0];
  uint8_t operand = rd8(c->a[2]);
  c->a[2] += 1;
  uint8_t jump_index = operand & JUMP_INDEX_MASK;
  uint8_t table_index = (uint8_t)(operand >> TABLE_INDEX_SHIFT);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | jump_index;
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | table_index;
  script_object_jump_index_write(object, jump_index);
  script_object_table_index_write(object, table_index);
  /* X keeps the last bit the lsr.b #4 shifted out. */
  c->x = (uint8_t)((operand >> (TABLE_INDEX_SHIFT - 1)) & 1);
  m68k_flags_move8(c, table_index);
  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  CHARGE(70 + 56 + 28 + 56 + 84 + 42 + 56 + 84 + 140 + 112);
  m68k_rts(c);
}
