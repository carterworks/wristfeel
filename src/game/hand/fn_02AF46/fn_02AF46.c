#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRRORED 0x80
#define LEFT_OF_CAMERA (-0x30)
#define RIGHT_OF_CAMERA 0x170

void hand_02AF46(struct cpu *c)
{
  SYNC(0x02AF46);

  int from_right = routine_5b8_side_choice_read() != 0;
  wr8(c->a[0] + routine_5b8_object_mirror_bit, from_right ? 0 : MIRRORED);

  uint16_t camera = (uint16_t)rd16(camera_x);
  uint16_t offset = (uint16_t)(from_right ? RIGHT_OF_CAMERA : LEFT_OF_CAMERA);
  uint16_t x = (uint16_t)(camera + offset);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | x;
  m68k_flags_add16(c, offset, camera, x);
  level_object_x_write(c->a[0], x);
  m68k_flags_move16(c, x);

  CHARGE(84);
  if (from_right)
    CHARGE(70);
  else
    CHARGE(56);
  CHARGE(112 + 84 + 56 + 84 + 112);
  m68k_rts(c);
}
