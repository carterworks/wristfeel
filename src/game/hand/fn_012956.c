#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PALETTE_LONGS 32
#define FULL_FLASH 7
#define WHITE_COLOUR_PAIR 0x00EEEEEEu

static void count_down(struct cpu *c)
{
  uint16_t count = (uint16_t)(c->d[0] - 1u);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | count;
  if (count != 0xFFFFu)
    CHARGE(70);
  else
    CHARGE(98);
}

void hand_012956(struct cpu *c)
{
  SYNC(0x012956);

  /* lea of an absolute short address sign-extends it, so a0 and a1 carry the high byte. */
  c->a[0] = (uint32_t)(int32_t)(int16_t)palette_saved_copy;
  c->a[1] = (uint32_t)(int32_t)(int16_t)palette_buffer;
  c->d[0] = PALETTE_LONGS - 1;
  m68k_flags_move32(c, c->d[0]);
  CHARGE(56 + 56 + 28);
  for (int restored = 0; restored < PALETTE_LONGS; restored++) {
    SYNC(0x012960);
    uint32_t colours = rd32(c->a[0]);
    wr32(c->a[1], colours);
    c->a[0] += 4;
    c->a[1] += 4;
    m68k_flags_move32(c, colours);
    CHARGE(140);
    count_down(c);
  }
  palette_flash_level_write(FULL_FLASH);
  m68k_flags_move16(c, FULL_FLASH);
  c->a[0] = (uint32_t)(int32_t)(int16_t)palette_buffer;
  c->a[1] = (uint32_t)(int32_t)(int16_t)palette_saved_copy;
  c->d[1] = WHITE_COLOUR_PAIR;
  c->d[0] = PALETTE_LONGS - 1;
  m68k_flags_move32(c, c->d[0]);
  CHARGE(112 + 84 + 56 + 56 + 84 + 28);
  for (int saved = 0; saved < PALETTE_LONGS; saved++) {
    SYNC(0x00632A);
    uint32_t colours = rd32(c->a[0]);
    wr32(c->a[1], colours);
    c->a[1] += 4;
    wr32(c->a[0], WHITE_COLOUR_PAIR);
    c->a[0] += 4;
    m68k_flags_move32(c, WHITE_COLOUR_PAIR);
    CHARGE(140 + 84);
    count_down(c);
  }
  CHARGE(112);
  m68k_rts(c);
}
