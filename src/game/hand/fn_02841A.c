#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STEP_LIMIT 8
#define NEXT_SUBPHASE 4

void hand_02841A(struct cpu *c)
{
  SYNC(0x02841A);

  uint32_t object = c->a[0];
  uint16_t step = level_object_step_read(object);
  if ((int16_t)step < STEP_LIMIT) {
    m68k_flags_cmp16(c, STEP_LIMIT, step, (uint16_t)(step - STEP_LIMIT));
    CHARGE(70 + 112 + 70 + 112);
  } else {
    level_object_subphase_write(object, NEXT_SUBPHASE);
    m68k_flags_move8(c, NEXT_SUBPHASE);
    CHARGE(70 + 112 + 56 + 112 + 112);
  }
  m68k_rts(c);
}
