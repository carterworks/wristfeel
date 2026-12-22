#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define EVERY_8_FRAMES_MASK 0x0007
#define COLOUR_STEP 0x0020

void hand_03A57C(struct cpu *c)
{
  SYNC(0x03A57C);

  uint16_t phase = (uint16_t)(frame_counter_read() & EVERY_8_FRAMES_MASK);
  if (phase != 0) {
    c->d[0] = (c->d[0] & 0xFFFF0000u) | phase;
    m68k_flags_logic16(c, phase);
    CHARGE(84 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }

  /* movea.w: the address is a word, sign-extended into a1. */
  uint32_t colour_byte =
      (uint32_t)(int16_t)((palette_saved_copy + palette_saved_copy_layout_last_colour_low_byte) &
                          0xFFFF);
  c->a[1] = colour_byte;
  uint8_t colour = rd8(colour_byte);
  uint16_t stepped = (uint16_t)(colour + COLOUR_STEP);
  wr8(colour_byte, (uint8_t)stepped);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | stepped;
  m68k_flags_add16(c, COLOUR_STEP, colour, stepped);
  m68k_flags_move8(c, stepped);

  CHARGE(84 + 56 + 56 + 56 + 56 + 56 + 56 + 112);
  m68k_rts(c);
}
