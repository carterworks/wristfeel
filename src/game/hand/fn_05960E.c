#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_05960E(struct cpu *c)
{
  SYNC(0x05960E);

  c->a[4] = story_corrupted_leaders_text_descriptor;

  CHARGE(56 + 70);
  m68k_jump_to(c, 0x05B314, 0x059612);
}
