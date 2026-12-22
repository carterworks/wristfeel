#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WATCHED_BUTTON_BIT 0x10
#define ENTERED_STATE 0x18

void hand_01E3A4(struct cpu *c)
{
  SYNC(0x01E3A4);

  uint8_t newly_pressed = rd8(pad1_state + pad_state_bytes_newly_pressed);
  int pressed = (newly_pressed & WATCHED_BUTTON_BIT) != 0;
  c->z = (uint8_t)!pressed;
  if (pressed) {
    level_object_state_write(c->a[0], ENTERED_STATE);
    m68k_flags_move8(c, ENTERED_STATE);
    CHARGE(112 + 70 + 112 + 112);
  } else {
    CHARGE(112 + 56 + 112);
  }
  m68k_rts(c);
}
