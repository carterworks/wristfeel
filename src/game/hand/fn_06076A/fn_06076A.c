#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define START_BUTTON 0x80
#define FLAG_SET 0xFF

void hand_06076A(struct cpu *c)
{
  SYNC(0x06076A);

  uint8_t newly_pressed = pad_state_bytes_newly_pressed_read(pad1_state);
  if ((newly_pressed & START_BUTTON) == 0) {
    /* btst only changes Z; N, V and C keep their values from before the call. */
    c->z = 1;
    CHARGE(70 + 112 + 70 + 112);
  } else {
    object_pair_position_layout_flag_write(object_pair_position, FLAG_SET);
    m68k_flags_move8(c, FLAG_SET);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
