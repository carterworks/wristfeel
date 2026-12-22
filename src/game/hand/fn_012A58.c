#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define COMPONENT_MASK 0x000F
#define COMPONENT_MAX 0x000E

void hand_012A58(struct cpu *c)
{
  SYNC(0x012A58);

  uint16_t component = (uint16_t)(c->d[1] & COMPONENT_MASK);
  uint16_t step = (uint16_t)c->d[6];
  uint16_t brightened = (uint16_t)(component + step);
  CHARGE(56 + 28 + 56 + 112);

  /* X survives from the add.w: neither the cmpi.w nor the move.w touches it. */
  c->x = (uint8_t)((uint32_t)component + step > 0xFFFFu);

  if ((int16_t)brightened <= COMPONENT_MAX) {
    m68k_flags_cmp16(c, COMPONENT_MAX, brightened, (uint32_t)(brightened - COMPONENT_MAX));
    CHARGE(70);
  } else {
    brightened = COMPONENT_MAX;
    m68k_flags_move16(c, brightened);
    CHARGE(56 + 56);
  }

  c->d[1] = (c->d[1] & 0xFFFF0000u) | brightened;
  m68k_rts(c);
}
