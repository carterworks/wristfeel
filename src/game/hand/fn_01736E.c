#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PAD_B 0x10u

void hand_01736E(struct cpu *c)
{
  SYNC(0x01736E);

  uint8_t pressed = pad_state_bytes_newly_pressed_read(pad1_state);
  /* btst leaves N, V and C alone and sets Z from the tested bit. */
  c->z = (uint8_t)((pressed & PAD_B) == 0);
  if (pressed & PAD_B) {
    CHARGE(112 + 70);
    m68k_jump_to(c, 0x015A4C, 0x017374);
  }
  CHARGE(112 + 84 + 112);
  m68k_rts(c);
}
