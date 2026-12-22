#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BUCKET_SHIFT 7
#define BUCKET_CAPACITY 0x3F

void hand_005324(struct cpu *c)
{
  SYNC(0x005324);

  uint32_t object = c->a[0];
  uint16_t bucket_offset = (uint16_t)(object_slot_layer_read(object) << BUCKET_SHIFT);
  uint32_t bucket = (uint32_t)(int16_t)object_draw_buckets + (uint32_t)(int16_t)bucket_offset;
  c->a[1] = bucket;
  /* lsl.w #7 of a zero-extended byte shifts out bit 9, always 0, into X. */
  c->x = 0;
  uint16_t count = rd16(bucket);
  c->d[0] = count;
  m68k_flags_cmp16(c, BUCKET_CAPACITY, count, (uint16_t)(count - BUCKET_CAPACITY));
  CHARGE(56 + 28 + 84 + 140 + 56 + 56 + 56);
  if ((int16_t)count >= BUCKET_CAPACITY) {
    CHARGE(70 + 112);
    m68k_rts(c);
    return;
  }

  uint16_t new_count = (uint16_t)(count + 1);
  wr16(bucket, new_count);
  uint16_t entry_offset = (uint16_t)(new_count + new_count);
  c->d[0] = entry_offset;
  /* X is the carry out of add.w d0,d0. */
  c->x = new_count >> 15;
  uint32_t entry = bucket + (uint32_t)(int16_t)entry_offset;
  c->a[1] = entry;
  wr16(entry, (uint16_t)object);
  m68k_flags_move16(c, (uint16_t)object);
  CHARGE(84 + 28 + 56 + 28 + 56 + 56 + 112);
  m68k_rts(c);
}
