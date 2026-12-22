#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ANIMATION_ENDED_BIT 0x04

void hand_05581C(struct cpu *c)
{
  SYNC(0x05581C);

  uint32_t object = c->a[0];
  uint8_t frame = rd8(c->a[2]);
  c->a[2] += 1;
  object_slot_frame_write(object, frame);
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags | ANIMATION_ENDED_BIT));
  m68k_flags_move8(c, frame);
  c->z = (uint8_t)((flags & ANIMATION_ENDED_BIT) == 0);
  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  CHARGE(70 + 112 + 140 + 140 + 112);
  m68k_rts(c);
}
