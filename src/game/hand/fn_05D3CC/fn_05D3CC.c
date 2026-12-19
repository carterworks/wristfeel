#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define NEXT_STATE_STEP 4

void hand_05D3CC(struct cpu *c)
{
  SYNC(0x05D3CC);

  uint32_t object = c->a[0];
  int decoder_busy = decompressor_save_flag_read() != 0;

  if (decoder_busy) {
    CHARGE(70 + 84 + 70 + 112 + 112);
  } else {
    uint8_t state = rd8(object + object_slot_state);
    wr8(object + object_slot_state, (uint8_t)(state + NEXT_STATE_STEP));
    CHARGE(70 + 84 + 56 + 112 + 112 + 112);
  }

  uint16_t countdown = object_slot_blink_mask_read(object);
  uint16_t decremented = (uint16_t)(countdown - 1u);
  object_slot_blink_mask_write(object, decremented);
  m68k_flags_sub16(c, 1, countdown, decremented);

  m68k_rts(c);
}
