#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C6E(struct cpu *c)
{
  SYNC(0x004C6E);
  uint16_t bits_left = (uint16_t)(c->d[1] - 1);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | bits_left;
  if (bits_left != 0xFFFFu) {
    CHARGE(70);
    m68k_jump_to(c, 0x004C76, 0x004C6E);
  } else {
    CHARGE(84 + 14);
    m68k_jump_to(c, 0x004C72, 0x004C6E);
  }
}
