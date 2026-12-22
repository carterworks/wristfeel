#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define HANDLER_PAIR_BYTES 8
#define HINT_HANDLER_OFFSET 0
#define FRAME_CALLBACK_OFFSET 4

static uint32_t pair_longword(uint32_t pair, uint32_t offset)
{
  return rd32(pair + offset);
}

void hand_008F32(struct cpu *c)
{
  SYNC(0x008F32);

  uint32_t scene = scene_id_read();
  uint32_t row = rd8(scene_hint_row_table + scene);
  uint32_t pair_offset = row * HANDLER_PAIR_BYTES;
  uint32_t pair = hint_handler_pair_table + pair_offset;

  uint32_t hint_handler = pair_longword(pair, HINT_HANDLER_OFFSET);
  uint32_t frame_callback = pair_longword(pair, FRAME_CALLBACK_OFFSET);
  hint_trampoline_layout_target_write(hint_trampoline, hint_handler);
  vint_frame_callback_write(frame_callback);

  c->d[0] = pair_offset;
  c->a[2] = pair;
  m68k_flags_move32(c, frame_callback);
  /* the lsl.l #3 left X at bit 29 of the row byte, which is always 0 */
  c->x = 0;

  CHARGE(28 + 84 + 98 + 56 + 42 + 84 + 196 + 196 + 112);
  m68k_rts(c);
}
