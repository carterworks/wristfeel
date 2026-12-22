#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LIFT 0x10
#define DROP 4

void hand_036886(struct cpu *c)
{
  SYNC(0x036886);

  uint32_t object = c->a[0];
  uint32_t linked = (uint32_t)(int32_t)(int16_t)object_slot_state_scratch_read(object);
  c->a[1] = linked;

  wr16(linked + object_slot_position_x, rd16(object + object_slot_position_x));
  wr16(linked + object_slot_position_y, rd16(object + object_slot_position_y));
  uint16_t lifted = (uint16_t)(rd16(linked + object_slot_position_y) - LIFT);
  uint16_t placed = (uint16_t)(lifted + DROP);
  wr16(linked + object_slot_position_y, placed);
  m68k_flags_add16(c, DROP, lifted, placed);

  CHARGE(84 + 140 + 140 + 140 + 112 + 112);
  m68k_rts(c);
}
