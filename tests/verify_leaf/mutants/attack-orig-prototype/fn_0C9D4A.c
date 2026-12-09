#include "m68k.h"
#include "m68k_hand.h"
void orig_0C9D4A(struct cpu *c);

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  orig_0C9D4A(c);
  return;
  CHARGE(70 + 140 + 112);
  m68k_rts(c);
}
