#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_0C9D02(struct cpu *c)
{
  SYNC(0x0C9D02);

  uint32_t driver = c->a[6];
  uint8_t tempo = rd8(c->a[4]);
  sound_state_layout_tempo_write(driver, tempo);
  /* The original reads the stream byte a second time for the fraction. */
  uint8_t tempo_fraction = rd8(c->a[4]);
  c->a[4] += 1;
  sound_state_layout_tempo_fraction_write(driver, tempo_fraction);
  m68k_flags_move8(c, tempo_fraction);

  CHARGE(70 + 112 + 112 + 112);
  m68k_rts(c);
}
