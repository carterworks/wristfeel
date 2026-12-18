#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FADE_MODE_DONE 2
#define FADE_MODE_FADE_OUT 1

void hand_0C9D6C(struct cpu *c)
{
  SYNC(0x0C9D6C);

  uint32_t sound = c->a[6];
  uint8_t mode = sound_state_layout_fade_mode_read(sound);

  if (mode == FADE_MODE_DONE) {
    m68k_flags_cmp8(c, FADE_MODE_DONE, mode, 0);
    CHARGE(70 + 112 + 70 + 112);
    m68k_rts(c);
    return;
  }

  sound_state_layout_fade_mode_write(sound, FADE_MODE_FADE_OUT);
  uint8_t fm_step = rd8(c->a[4]);
  c->a[4] += 1;
  sound_state_layout_fm_fade_step_write(sound, fm_step);
  uint8_t psg_step = rd8(c->a[4]);
  c->a[4] += 1;
  sound_state_layout_psg_fade_step_write(sound, psg_step);
  m68k_flags_move8(c, psg_step);

  CHARGE(70 + 112 + 84 + 112 + 112 + 112 + 112);
  m68k_rts(c);
}
