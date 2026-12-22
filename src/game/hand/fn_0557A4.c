#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define END_OF_COMMANDS 0x80

void hand_0557A4(struct cpu *c)
{
  SYNC(0x0557A4);

  uint32_t cursor = script_object_script_cursor_read(c->a[0]);
  uint8_t command = rd8(cursor);
  c->a[2] = cursor + 1;
  c->d[1] = command;
  m68k_flags_move8(c, command);

  if (command & END_OF_COMMANDS) {
    CHARGE(112 + 28 + 56 + 70);
    m68k_jump_to(c, 0x055828, 0x0557AC);
    return;
  }
  uint32_t target = (0x0557B8u + command) & 0xFFFFFFu;
  CHARGE(112 + 28 + 56 + 56 + 98);
  m68k_jump_to(c, target, 0x0557AE);
}
