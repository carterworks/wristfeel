#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_004C84(struct cpu *c)
{
  SYNC(0x004C84);
  uint16_t bytes_left = (uint16_t)(c->d[3] - 1);
  c->d[3] = (c->d[3] & 0xFFFF0000u) | bytes_left;
  if (bytes_left != 0xFFFFu) {
    CHARGE(70);
    m68k_jump_to(c, 0x004C82, 0x004C84);
  } else {
    CHARGE(84 + 14);
    m68k_jump_to(c, 0x004C88, 0x004C84);
  }
}
