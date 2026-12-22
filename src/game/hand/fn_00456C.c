#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HELD_A 0x4000u
#define HELD_C 0x2000u
#define HELD_B 0x1000u
#define PRESSED_A 0x40u
#define PRESSED_C 0x20u
#define PRESSED_B 0x10u

static void copy_button(struct cpu *c, uint32_t from, uint32_t to)
{
  uint32_t pad = c->d[1];
  c->z = (uint8_t)((pad & from) == 0);
  if (!(pad & from)) {
    CHARGE(70 + 70);
    return;
  }
  uint32_t remapped = c->d[6];
  c->z = (uint8_t)((remapped & to) == 0);
  c->d[6] = remapped | to;
  CHARGE(70 + 56 + 70);
}

void hand_00456C(struct cpu *c)
{
  SYNC(0x00456C);

  CHARGE(70);
  copy_button(c, HELD_A, HELD_B);
  copy_button(c, HELD_B, HELD_C);
  copy_button(c, HELD_C, HELD_B);

  SYNC(0x004592);

  copy_button(c, PRESSED_A, PRESSED_B);
  copy_button(c, PRESSED_B, PRESSED_C);
  copy_button(c, PRESSED_C, PRESSED_B);
  CHARGE(112);
  m68k_rts(c);
}
