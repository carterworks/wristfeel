#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01208A(struct cpu *c)
{
  SYNC(0x01208A);

  CHARGE(112);
  m68k_rts(c);
}
