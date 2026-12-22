#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FREE_ON_RETURN_BIT 0x01

void hand_053A74(struct cpu *c)
{
  SYNC(0x053A74);

  uint8_t flags = object_slot_flags_read(c->a[0]);
  if ((flags & FREE_ON_RETURN_BIT) == 0) {
    c->z = 1;
    CHARGE(112 + 70 + 112);
  } else {
    /* Replacing the return address makes the rts below free the object. */
    wr32(c->a[7], object_free_jump_b_addr);
    m68k_flags_move32(c, object_free_jump_b_addr);
    CHARGE(112 + 56 + 140 + 112);
  }
  m68k_rts(c);
}
