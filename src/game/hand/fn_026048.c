#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MIRROR_FLAG 0x80u
#define OTHER_FLAGS 0x7Fu

void hand_026048(struct cpu *c)
{
  SYNC(0x026048);

  uint8_t source_mirror = (uint8_t)(object_slot_flags_read(c->a[5]) & MIRROR_FLAG);
  uint8_t kept_flags = (uint8_t)(object_slot_flags_read(c->a[0]) & OTHER_FLAGS);
  uint8_t flags = (uint8_t)(kept_flags | source_mirror);
  object_slot_flags_write(c->a[0], flags);

  c->d[0] = (c->d[0] & 0xFFFFFF00u) | source_mirror;
  c->d[1] = (c->d[1] & 0xFFFFFF00u) | flags;
  m68k_flags_move8(c, flags);

  CHARGE(84 + 56 + 84 + 56 + 28 + 84 + 112);
  m68k_rts(c);
}
