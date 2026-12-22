#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_014658(struct cpu *c)
{
  SYNC(0x014658);

  c->a[3] = scene_0_scroll_bands;

  CHARGE(70 + 84 + 70);
  m68k_jump_to(c, 0x014E58, 0x014834);
}
