#include "m68k.h"
#include "m68k_hand.h"

void hand_0C9CD0(struct cpu *c)
{
  SYNC(0x0C9CD0);
  uint32_t value = c->d[5] & 0xFFFFu;
  uint32_t subtracted = (value - 0xE0u) & 0xFFFFu;
  uint32_t shifted = (subtracted << 2) & 0xFFFFu;
  c->d[5] = (c->d[5] & 0xFFFF0000u) | shifted;
  uint32_t carry = (subtracted >> 14) & 1u;
  c->x = (uint8_t)carry;
  c->c = (uint8_t)carry;
  c->v = 0;
  c->n = (uint8_t)((shifted >> 15) & 1u);
  c->z = (uint8_t)(shifted == 0);
  CHARGE(56 + 42 + 28 + 98);
  uint32_t target =
      (0x000C9CDAu + (uint32_t)(int32_t)(int16_t)shifted) & 0xFFFFFFu;
  if (shifted == 8u) {
    target = (target + 4u) & 0xFFFFFFu;
  }
  m68k_jump_to(c, target, 0x0C9CD6);
}
