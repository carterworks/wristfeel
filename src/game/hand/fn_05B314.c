#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define DESCRIPTOR_SIZE 0x14

void hand_05B314(struct cpu *c)
{
  SYNC(0x05B314);
  c->a[2] = c->a[4] + DESCRIPTOR_SIZE;
  CHARGE(56);
  m68k_jump_to(c, 0x05B318, 0x05B314);
}
