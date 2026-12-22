#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_00765A(struct cpu *c)
{
  SYNC(0x00765A);

  uint32_t cell_pair = c->d[4];
  uint32_t destination = c->a[2];
  wr32(destination, cell_pair);
  c->a[2] = destination + 4;
  m68k_flags_move32(c, cell_pair);

  CHARGE(84 + 112);
  m68k_rts(c);
}
