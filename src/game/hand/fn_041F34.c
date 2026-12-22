#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define STATUS_PROBE_X_PAST 0x10
#define STATUS_PROBE_Y_AT_OR_BELOW 0x20

void hand_041F34(struct cpu *c)
{
  SYNC(0x041F34);

  uint32_t object = c->a[0];
  uint16_t probe_x = (uint16_t)c->d[1];
  uint16_t probe_y = (uint16_t)c->d[2];
  uint16_t position_x = rd16(object + object_slot_position_x);
  uint16_t position_y = rd16(object + object_slot_position_y);

  int probe_x_past = probe_x > position_x;
  int probe_y_at_or_below = probe_y <= position_y;

  uint8_t status = rd8(object + object_slot_status);
  status &= (uint8_t)~(STATUS_PROBE_X_PAST | STATUS_PROBE_Y_AT_OR_BELOW);
  if (probe_x_past)
    status |= STATUS_PROBE_X_PAST;
  if (probe_y_at_or_below)
    status |= STATUS_PROBE_Y_AT_OR_BELOW;
  wr8(object + object_slot_status, status);

  m68k_flags_cmp16(c, position_y, probe_y, (uint16_t)(probe_y - position_y));
  /* bset #5 runs after the compare and sees bit 5 clear (bclr #5 just before), so Z is 1 on this path. */
  if (probe_y_at_or_below)
    c->z = 1;

  if (probe_x_past)
    CHARGE(140 + 84 + 140 + 84 + 112 + 70);
  else
    CHARGE(140 + 84 + 140 + 84 + 112 + 56 + 140);
  if (probe_y_at_or_below)
    CHARGE(56 + 140);
  else
    CHARGE(70);
  m68k_rts(c);
}
