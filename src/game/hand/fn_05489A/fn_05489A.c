#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define ALLOC_FRAME_MASK 7
#define ALLOC_FRAME 7
#define RECORD_COUNT 40
#define RECORD_BYTES 8
#define RECORD_IN_USE 1
#define PARITY_BIT 0x02
#define PARITY_MASK 0x01

static uint32_t with_low_word(uint32_t reg, uint16_t low_word)
{
  return (reg & 0xFFFF0000u) | low_word;
}

static uint32_t with_low_byte(uint32_t reg, uint8_t low_byte)
{
  return (reg & 0xFFFFFF00u) | low_byte;
}

void hand_05489A(struct cpu *c)
{
  SYNC(0x05489A);

  uint16_t frame_phase = (uint16_t)(frame_counter_read() & ALLOC_FRAME_MASK);
  c->d[0] = with_low_word(c->d[0], frame_phase);
  m68k_flags_cmp16(c, ALLOC_FRAME, frame_phase, (uint16_t)(frame_phase - ALLOC_FRAME));
  if (frame_phase != ALLOC_FRAME) {
    CHARGE(84 + 56 + 56 + 70 + 112);
    m68k_rts(c);
    return;
  }
  c->a[0] = (uint32_t)(int32_t)(int16_t)(uint16_t)sprite_record_buffer;
  c->d[7] = with_low_word(c->d[7], RECORD_COUNT - 1);
  m68k_flags_move16(c, RECORD_COUNT - 1);
  CHARGE(84 + 56 + 56 + 56 + 56 + 56);

  for (;;) {
    SYNC(0x0548B0);

    uint8_t record_flags = sprite_record_flags_read(c->a[0]);
    m68k_flags_move8(c, record_flags);
    if (record_flags == 0)
      break;
    c->a[0] += RECORD_BYTES;
    uint16_t records_left = (uint16_t)((uint16_t)c->d[7] - 1);
    c->d[7] = with_low_word(c->d[7], records_left);
    if (records_left == 0xFFFF) {
      CHARGE(56 + 56 + 56 + 98 + 112);
      m68k_rts(c);
      return;
    }
    CHARGE(56 + 56 + 56 + 70);
  }

  uint32_t record = c->a[0];
  uint8_t parity = sprite_record_parity_read();
  CHARGE(56 + 70 + 112 + 84);
  if (parity == 0) {
    sprite_record_flags_write(record, (uint8_t)(RECORD_IN_USE & ~PARITY_BIT));
    CHARGE(56 + 140 + 70);
  } else {
    sprite_record_flags_write(record, (uint8_t)(RECORD_IN_USE | PARITY_BIT));
    CHARGE(70 + 140);
  }
  sprite_record_parity_copy_write(record, parity);
  uint8_t next_parity = (uint8_t)(~parity & PARITY_MASK);
  c->d[0] = with_low_byte(c->d[0], next_parity);
  sprite_record_parity_write(next_parity);
  m68k_flags_logic8(c, next_parity);
  CHARGE(84 + 28 + 56 + 84 + 112);
  m68k_rts(c);
}
