#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_005348(struct cpu *c)
{
  SYNC(0x005348);

  uint32_t zero = 0;
  uint32_t head = object_list_heads | 0xFFFF0000u;
  uint32_t remaining = 7;
  c->d[0] = with_low_word(c->d[0], zero);
  c->a[0] = head;
  c->d[7] = with_low_word(c->d[7], remaining);
  m68k_flags_move16(c, remaining);
  CHARGE(56 + 56 + 56);

  for (;;) {
    SYNC(0x005354);
    wr16(head, zero);
    head += 2;
    c->a[0] = head;
    m68k_flags_move16(c, zero);
    remaining = (remaining - 1) & 0xFFFFu;
    c->d[7] = with_low_word(c->d[7], remaining);
    if (remaining == 0xFFFFu) {
      break;
    }
    CHARGE(56 + 70);
  }

  head = object_pool | 0xFFFF0000u;
  c->a[0] = head;
  object_list_heads_layout_free_write(object_list_heads, (uint16_t)head);
  remaining = 0x52;
  c->d[7] = with_low_word(c->d[7], remaining);
  m68k_flags_move16(c, remaining);
  CHARGE(56 + 84 + 14 + 56 + 84 + 56);

  for (;;) {
    SYNC(0x005366);
    c->a[1] = (uint32_t)(int32_t)(int16_t)c->a[0];
    c->a[0] += 0x50;
    object_slot_next_write(c->a[1], (uint16_t)c->a[0]);
    m68k_flags_move16(c, c->a[0]);
    remaining = (remaining - 1) & 0xFFFFu;
    c->d[7] = with_low_word(c->d[7], remaining);
    if (remaining == 0xFFFFu) {
      break;
    }
    CHARGE(28 + 84 + 84 + 70);
  }

  object_slot_next_write(c->a[1], 0);
  m68k_flags_move16(c, 0);
  CHARGE(28 + 84 + 84 + 84 + 14 + 84 + 112);
  m68k_rts(c);
}
