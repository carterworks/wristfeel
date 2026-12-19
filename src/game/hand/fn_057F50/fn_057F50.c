#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_057F50(struct cpu *c)
{
  SYNC(0x057F50);

  uint8_t state = level_object_state_read(c->a[0]);
  c->d[0] = state;
  m68k_flags_move8(c, state);

  uint32_t target = (0x057F5Au + state) & 0xFFFFFFu;
  CHARGE(28 + 84 + 98);
  m68k_jump_to(c, target, 0x057F56);
}
