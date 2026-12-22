#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D80(struct cpu *c)
{
  SYNC(0x0C9D80);

  uint8_t pal = rd8(is_pal);

  if (pal == 0) {
    c->a[4] += 1;
    m68k_flags_logic8(c, pal);
    CHARGE(70 + 112 + 84 + 112 + 112);
    m68k_rts(c);
    return;
  }

  uint8_t tempo = rd8(c->a[4]);
  c->a[4] += 1;
  sound_state_layout_tempo_write(c->a[6], tempo);
  m68k_flags_move8(c, tempo);

  CHARGE(70 + 112 + 70 + 112 + 112);
  m68k_rts(c);
}
