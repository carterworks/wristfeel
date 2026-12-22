#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0557B2(struct cpu *c)
{
  SYNC(0x0557B2);

  uint32_t script = c->a[2];
  script_object_script_cursor_write(c->a[0], script);
  m68k_flags_move32(c, script);

  CHARGE(112 + 70);
  m68k_jump_to(c, 0x0557A4, 0x0557B6);
}
