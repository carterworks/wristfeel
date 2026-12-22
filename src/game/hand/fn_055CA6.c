#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_055CA6(struct cpu *c)
{
  SYNC(0x055CA6);

  uint8_t mode = script_object_mode_read(c->a[0]);
  if (mode == 0) {
    c->d[1] = 0;
    m68k_flags_move8(c, 0);
    CHARGE(28 + 84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t doubled = (uint16_t)((mode - 1) * 2);
  uint16_t entry_offset = (uint16_t)(doubled + doubled);
  c->d[1] = entry_offset;
  m68k_flags_add16(c, doubled, doubled, entry_offset);

  uint32_t target = (0x055CBAu + entry_offset) & 0xFFFFFFu;
  CHARGE(28 + 84 + 56 + 28 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x055CB4);
}
