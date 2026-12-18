#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRROR_BIT 0x80
#define BIT_6 0x40

void hand_03A4FE(struct cpu *c)
{
  SYNC(0x03A4FE);

  uint32_t object = c->a[0];
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)((flags & (~MIRROR_BIT & 0xFF)) | BIT_6));
  /* Z is the test of bit 6 made by the second bit instruction, before it changes the bit. */
  c->z = (uint8_t)((flags & BIT_6) == 0);

  CHARGE(70 + 140 + 140 + 112);
  m68k_rts(c);
}
