#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_042626(struct cpu *c)
{
  SYNC(0x042626);

  c->a[1] = vdp_static_upload_script;

  CHARGE(84 + 84);
  m68k_jump_to(c, 0x006C90, 0x04262C);
}
