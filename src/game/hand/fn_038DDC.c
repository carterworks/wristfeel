#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define RECORD_SIZE 4

void hand_038DDC(struct cpu *c)
{
  SYNC(0x038DDC);

  uint8_t index = rd8(c->a[0] + launcher_object_record_index);
  uint16_t record_offset = (uint16_t)(index * RECORD_SIZE);
  /* lea of a short address: the register holds it sign-extended. */
  uint32_t records = (uint32_t)(int32_t)(int16_t)launched_object_records;

  c->a[1] = records + record_offset;
  c->d[0] = record_offset;
  m68k_flags_logic16(c, record_offset);
  /* lsl clears X: an index byte shifted left twice never reaches bit 15. */
  c->x = 0;
  CHARGE(56 + 28 + 84 + 42 + 28 + 56 + 112);
  m68k_rts(c);
}
