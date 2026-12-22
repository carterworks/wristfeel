#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ON_SCREEN_X_MIN 0x60
#define ON_SCREEN_X_MAX 0x1E0
#define ON_SCREEN_Y_MIN 0x60
#define ON_SCREEN_Y_MAX 0x180

void hand_0058C6(struct cpu *c)
{
  SYNC(0x0058C6);

  uint32_t object = c->a[0];
  uint32_t off_screen = 1;
  int16_t screen_x = (int16_t)object_slot_screen_x_read(object);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)screen_x;
  if (screen_x < ON_SCREEN_X_MIN) {
    CHARGE(84 + 56 + 70);
  } else if (screen_x > ON_SCREEN_X_MAX) {
    CHARGE(84 + 56 + 56 + 56 + 70);
  } else {
    int16_t screen_y = (int16_t)object_slot_screen_y_read(object);
    c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint16_t)screen_y;
    CHARGE(84 + 56 + 56 + 56 + 56);
    if (screen_y < ON_SCREEN_Y_MIN) {
      CHARGE(84 + 56 + 70);
    } else if (screen_y > ON_SCREEN_Y_MAX) {
      CHARGE(84 + 56 + 56 + 56 + 70);
    } else {
      off_screen = 0;
      CHARGE(84 + 56 + 56 + 56 + 56);
    }
  }

  c->d[0] = off_screen;
  m68k_flags_move32(c, off_screen);
  CHARGE(28 + 112);
  m68k_rts(c);
}
