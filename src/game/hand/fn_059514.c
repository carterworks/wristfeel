#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_059514(struct cpu *c)
{
  SYNC(0x059514);

  c->a[4] = story_far_off_galaxy_text_descriptor;

  CHARGE(56 + 70);
  m68k_jump_to(c, 0x05B314, 0x059518);
}
