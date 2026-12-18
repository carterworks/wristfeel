#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define QUEUE_SLOTS 8

void hand_006474(struct cpu *c)
{
  SYNC(0x006474);

  uint32_t saved_a1 = c->a[1];
  uint32_t pushed_slot = c->a[7] - 4u;
  wr32(pushed_slot, c->a[1]);
  m68k_refresh_skip(c, 56);
  uint16_t queued = sound_command_count_read();
  uint32_t index = (uint32_t)(int32_t)(int16_t)queued;

  if (index < QUEUE_SLOTS) {
    wr8(sound_command_queue + index, (uint8_t)c->d[0]);
    uint16_t next = (uint16_t)(queued + 1);
    sound_command_count_write(next);
    m68k_flags_add16(c, 1, queued, next);
    /* The pushed copy of a1 sits in queue slots 0-3, so a store there changes what the pop reads back. */
    c->a[1] = saved_a1;
    m68k_refresh_skip(c, 112 + 84 + 70 + 56 + 84 + 112 + 56);
    CHARGE(112 + 84 + 70 + 56 + 84 + 112 + 140 + 112);
  } else {
    m68k_flags_cmp32(c, QUEUE_SLOTS, index, index - QUEUE_SLOTS);
    c->a[1] = saved_a1;
    m68k_refresh_skip(c, 112 + 84 + 70 + 70 + 56);
    CHARGE(112 + 84 + 70 + 70 + 140 + 112);
  }
  m68k_rts(c);
}
