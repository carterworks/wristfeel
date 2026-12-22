#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FADE_MODE_FADE_IN 0x80

void hand_0C9D70(struct cpu *c)
{
  SYNC(0x0C9D70);

  uint32_t sound = c->a[6];
  sound_state_layout_fade_mode_write(sound, FADE_MODE_FADE_IN);
  m68k_flags_move8(c, FADE_MODE_FADE_IN);

  CHARGE(70 + 112 + 112);
  m68k_rts(c);
}
