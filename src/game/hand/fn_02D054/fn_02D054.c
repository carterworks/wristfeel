#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_UNMIRRORED_FRAME 6
#define MIRRORED_FRAME_OFFSET 7
#define MIRROR_BIT 0x80

void hand_02D054(struct cpu *c)
{
  SYNC(0x02D054);

  uint32_t object = c->a[0];
  uint8_t frame = object_slot_frame_read(object);
  uint8_t flags = object_slot_flags_read(object);
  if ((int8_t)frame <= LAST_UNMIRRORED_FRAME) {
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | frame;
    object_slot_flags_write(object, (uint8_t)(flags & (0xFFu ^ MIRROR_BIT)));
    m68k_flags_cmp8(c, LAST_UNMIRRORED_FRAME, frame, (uint8_t)(frame - LAST_UNMIRRORED_FRAME));
    CHARGE(84 + 56 + 56 + 140 + 112);
  } else {
    uint8_t folded = (uint8_t)(frame - MIRRORED_FRAME_OFFSET);
    c->d[0] = (c->d[0] & 0xFFFFFF00u) | folded;
    object_slot_frame_write(object, folded);
    object_slot_flags_write(object, (uint8_t)(flags | MIRROR_BIT));
    /* X survives from the subq.b, which never borrows for a frame above 6. */
    c->x = 0;
    m68k_flags_move8(c, folded);
    CHARGE(84 + 56 + 70 + 28 + 84 + 140 + 112);
  }
  /* Z is the bit test of the bclr or bset, made before the bit changes. */
  c->z = (uint8_t)((flags & MIRROR_BIT) == 0);
  m68k_rts(c);
}
