#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RESTART_FRAME_INDEX 0xFF

void hand_0557CC(struct cpu *c)
{
  SYNC(0x0557CC);

  uint32_t object = c->a[0];
  uint8_t animation_number = rd8(c->a[2]);
  c->a[2] += 1;
  uint16_t number_word = (uint16_t)((c->d[1] & 0xFF00u) | animation_number);
  uint16_t animation_offset = (uint16_t)(number_word * 2u);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | animation_offset;
  object_slot_animation_write(object, animation_offset);
  object_slot_frame_index_write(object, RESTART_FRAME_INDEX);

  m68k_flags_move8(c, RESTART_FRAME_INDEX);
  /* X keeps the carry of the doubling: the stores after it leave X alone. */
  c->x = (uint8_t)(number_word >> 15);
  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  CHARGE(70 + 56 + 28 + 84 + 112 + 140 + 112);
  m68k_rts(c);
}
