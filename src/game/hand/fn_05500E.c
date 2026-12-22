#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05500E(struct cpu *c)
{
  SYNC(0x05500E);
  CHARGE(70);
  m68k_jump_to(c, 0x05502A, 0x05500E);
}
