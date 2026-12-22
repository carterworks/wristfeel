#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05584C(struct cpu *c)
{
  SYNC(0x05584C);
  CHARGE(70 + 70);
  m68k_jump_to(c, 0x055CA6, 0x0558C2);
}
