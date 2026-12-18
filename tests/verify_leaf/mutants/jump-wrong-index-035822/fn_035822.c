#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_035822(struct cpu *c)
{
  SYNC(0x035822);

  c->a[1] = 0xFFFFC000u;
  wr8(object_draw_enable, 0);
  uint32_t state = rd8(c->a[0] + object_slot_state);
  uint32_t masked = state & 0x7Fu;
  uint32_t doubled = (masked + masked) & 0xFFFFu;
  uint32_t shifted = (doubled + doubled) & 0xFFFFu;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | shifted;
  m68k_flags_add16(c, doubled, doubled, shifted);

  uint32_t target =
      (0x0003583Cu + (uint32_t)(int32_t)(int16_t)shifted) & 0xFFFFFFu;
  if (masked == 1u) {
    target = (target + 4u) & 0xFFFFFFu;
  }
  CHARGE(112 + 56 + 84 + 56 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x035838);
}
