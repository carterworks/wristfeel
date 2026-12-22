#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define LAST_RECORD 9
#define RECORD_BYTES 4
#define RANKED_KEY 0xFF

void hand_022D38(struct cpu *c)
{
  SYNC(0x022D38);

  c->a[3] = (uint32_t)(int16_t)level_effect_records;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | LAST_RECORD;
  m68k_flags_move16(c, LAST_RECORD);
  CHARGE(56 + 56);

  uint8_t key = (uint8_t)c->d[0];
  for (;;) {
    SYNC(0x022D40);
    uint8_t other_key = rd8(c->a[3] + level_effect_record_order_key);
    m68k_flags_cmp8(c, other_key, key, (uint8_t)(key - other_key));
    if ((int8_t)key < (int8_t)other_key) {
      CHARGE(84 + 70 + 112);
      m68k_rts(c);
      return;
    }
    c->a[3] += RECORD_BYTES;
    uint16_t remaining = (uint16_t)(c->d[1] - 1);
    c->d[1] = (c->d[1] & 0xFFFF0000u) | remaining;
    if (remaining == 0xFFFF)
      break;
    CHARGE(84 + 56 + 84 + 70);
  }

  uint32_t record = c->a[2];
  uint8_t rank = (uint8_t)c->d[6];
  wr8(record + level_effect_record_order_rank, rank);
  uint8_t next_rank = (uint8_t)(rank + 1);
  c->d[6] = (c->d[6] & 0xFFFFFF00u) | next_rank;
  m68k_flags_add8(c, 1, rank, next_rank);
  wr8(record + level_effect_record_order_key, RANKED_KEY);
  m68k_flags_move8(c, RANKED_KEY);

  CHARGE(84 + 56 + 84 + 98 + 84 + 28 + 112 + 112);
  m68k_rts(c);
}
