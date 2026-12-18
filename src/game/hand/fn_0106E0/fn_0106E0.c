#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATE_TABLE_ENTRY_BYTES 4
#define NEXT_STATE_FRAME 2

void hand_0106E0(struct cpu *c)
{
  SYNC(0x0106E0);

  uint32_t object = c->a[0];
  uint8_t state = rd8(object + level_object_state);
  uint8_t next_state = (uint8_t)(state + STATE_TABLE_ENTRY_BYTES);
  wr8(object + level_object_state, next_state);
  wr8(object + object_slot_frame, NEXT_STATE_FRAME);

  /* X survives from the addq on the state byte; the move.b to the frame sets the rest. */
  c->x = (uint8_t)(state + STATE_TABLE_ENTRY_BYTES > 0xFF);
  m68k_flags_move8(c, NEXT_STATE_FRAME);
  CHARGE(70 + 112 + 112 + 112);
  m68k_rts(c);
}
