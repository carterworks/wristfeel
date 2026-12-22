#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define FILLED_MODE 8
#define LAST_RECORD 9
#define RECORD_BYTES 4

void hand_022C74(struct cpu *c)
{
  SYNC(0x022C74);

  level_effect_record_mode_write(FILLED_MODE);
  c->a[2] = (uint32_t)(int16_t)level_effect_records;
  c->a[3] = level_effect_record_base_table;
  c->d[0] = 0;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | LAST_RECORD;
  m68k_flags_move16(c, LAST_RECORD);
  CHARGE(112 + 56 + 84 + 28 + 56);

  for (;;) {
    SYNC(0x022C8A);
    uint32_t record = c->a[2];
    wr8(record + level_effect_record_base, rd8(c->a[3]));
    c->a[3] += 1;
    wr8(record + level_effect_record_phase, 0);
    wr16(record + level_effect_record_order_key, 0);
    c->a[2] = record + RECORD_BYTES;
    m68k_flags_move16(c, 0);
    uint16_t remaining = (uint16_t)(c->d[1] - 1);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF)
      break;
    CHARGE(84 + 56 + 56 + 70);
  }

  CHARGE(84 + 56 + 56 + 98 + 112);
  m68k_rts(c);
}
