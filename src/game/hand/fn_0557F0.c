#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0557F0(struct cpu *c)
{
  SYNC(0x0557F0);

  c->a[2] += 1;
  script_object_mode_write(c->a[0], 0);
  m68k_flags_move8(c, 0);
  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);

  CHARGE(70 + 56 + 112 + 140 + 112);
  m68k_rts(c);
}
