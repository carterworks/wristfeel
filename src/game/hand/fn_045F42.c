#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

void hand_045F42(struct cpu *c)
{
  SYNC(0x045F42);

  uint32_t spawned = scene_3_spawned_flags_read();
  if (spawned != 0) {
    m68k_flags_logic32(c, spawned);
    CHARGE(70 + 112 + 70 + 112);
  } else {
    /* Only the integer word: the fraction of the 16.16 value is kept. */
    wr16(scene_3_moving_y_fixed, 0);
    m68k_flags_move16(c, 0);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
