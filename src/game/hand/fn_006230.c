#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_WORD_INDEX 0x3F

void hand_006230(struct cpu *c)
{
  SYNC(0x006230);

  c->d[2] = LAST_WORD_INDEX;
  /* lea with an absolute short address sign-extends it into the full 32-bit register. */
  c->a[0] = (uint32_t)(int32_t)(int16_t)hint_palette_saved_copy;
  c->a[1] = (uint32_t)(int32_t)(int16_t)hint_palette_buffer;
  uint32_t mask_cursor = palette_fade_mask;
  c->d[0] = rd32(mask_cursor);
  mask_cursor += 4;
  c->d[1] = rd32(mask_cursor);
  /* The long movem moves the refresh deadline; c->cycles is still the entry, so the 140 clocks before the movem count too. */
  m68k_refresh_skip(c, 28 + 56 + 56 + 112);
  m68k_flags_move32(c, LAST_WORD_INDEX);
  CHARGE(28 + 56 + 56 + 112 + 112);

  for (;;) {
    SYNC(0x006240);
    /* The two roxl.l shift the 64-bit mask d0:d1 left through X, so X carries into d1 and out of d0. */
    uint32_t low_out = c->d[1] >> 31;
    c->d[1] = (c->d[1] << 1) | c->x;
    uint32_t word_selected = c->d[0] >> 31;
    c->d[0] = (c->d[0] << 1) | low_out;
    c->x = c->c = (uint8_t)word_selected;
    c->n = (uint8_t)(c->d[0] >> 31);
    c->z = (uint8_t)(c->d[0] == 0);
    c->v = 0;
    if (word_selected) {
      uint16_t word = rd16(c->a[0]);
      wr16(c->a[1], word);
      m68k_flags_move16(c, word);
      CHARGE(56 + 14 + 56 + 14 + 56 + 84 + 70);
    } else {
      CHARGE(56 + 14 + 56 + 14 + 70 + 56 + 56);
    }
    c->a[0] += 2;
    c->a[1] += 2;

    uint16_t remaining = (uint16_t)(c->d[2] - 1);
    c->d[2] = (c->d[2] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFFu) {
      CHARGE(98 + 112);
      break;
    }
    CHARGE(70);
  }
  m68k_rts(c);
}
