#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FIRST_ADVANCING_SUBSTATE 2
#define FRAME_ADVANCE 3

void hand_04D7BE(struct cpu *c)
{
  SYNC(0x04D7BE);

  uint32_t object = c->a[0];
  uint8_t substate = rd8(object + level_object_substate);
  if ((int8_t)substate < FIRST_ADVANCING_SUBSTATE) {
    m68k_flags_cmp8(c, FIRST_ADVANCING_SUBSTATE, substate,
                    (uint8_t)(substate - FIRST_ADVANCING_SUBSTATE));
    CHARGE(112 + 70 + 112);
  } else {
    uint8_t frame = rd8(object + object_slot_frame);
    uint8_t advanced = (uint8_t)(frame + FRAME_ADVANCE);
    wr8(object + object_slot_frame, advanced);
    m68k_flags_add8(c, FRAME_ADVANCE, frame, advanced);
    CHARGE(112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
