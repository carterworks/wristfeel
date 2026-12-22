#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define CLEAR_REQUEST 0x80u
#define LAYER_MASK 0x7Fu
#define FLAGS_BIT_4 0x10u

void hand_0557C8(struct cpu *c)
{
  SYNC(0x0557C8);

  uint32_t object = c->a[0];
  uint8_t operand = rd8(c->a[2]);
  c->a[2] += 1;
  uint8_t flags = object_slot_flags_read(object);

  uint8_t layer;
  if (operand & CLEAR_REQUEST) {
    object_slot_flags_write(object, (uint8_t)(flags & (~FLAGS_BIT_4 & 0xFF)));
    layer = (uint8_t)(operand & LAYER_MASK);
    CHARGE(70 + 56 + 56 + 140 + 56 + 84 + 140 + 112);
  } else {
    object_slot_flags_write(object, (uint8_t)(flags | FLAGS_BIT_4));
    layer = operand;
    CHARGE(70 + 56 + 70 + 140 + 84 + 140 + 112);
  }
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | layer;
  object_slot_layer_write(object, layer);
  m68k_flags_move8(c, layer);

  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  m68k_rts(c);
}
