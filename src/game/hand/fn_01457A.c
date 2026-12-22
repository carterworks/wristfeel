#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_01457A(struct cpu *c)
{
  SYNC(0x01457A);
  CHARGE(70);
  m68k_jump_to(c, 0x0146A0, 0x01457A);
}
