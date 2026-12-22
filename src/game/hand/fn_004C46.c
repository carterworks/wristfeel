#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C46(struct cpu *c)
{
  SYNC(0x004C46);
  uint16_t bits_left = (uint16_t)(c->d[1] - 1);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | bits_left;
  if (bits_left != 0xFFFFu) {
    CHARGE(70);
    m68k_jump_to(c, 0x004C4E, 0x004C46);
  } else {
    CHARGE(84 + 14);
    m68k_jump_to(c, 0x004C4A, 0x004C46);
  }
}
