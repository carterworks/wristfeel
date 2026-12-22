#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MARK 3

void hand_0301CC(struct cpu *c)
{
  SYNC(0x0301CC);

  uint32_t index = level_object_substate_read(c->a[0]);
  c->d[0] = index;
  wr8(c->a[1] + index, MARK);
  m68k_flags_move8(c, MARK);

  CHARGE(70 + 28 + 84 + 126 + 112);
  m68k_rts(c);
}
