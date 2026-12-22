#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define PENDING_BIT 0x80u
#define ANIMATION_ENDED_BIT 0x04u
#define DMA_PENDING 0xFF
#define TILE_INDEX_MASK 0x0FFF
#define LENGTH_REGISTERS 0x93009400u

void hand_055E76(struct cpu *c)
{
  SYNC(0x055E76);

  uint32_t object = c->a[0];
  uint32_t record = 0xFFFF0000u | level_upload_records;
  c->a[2] = record;
  uint8_t record_pending = tile_stream_record_pending_read(record);
  tile_stream_record_pending_write(record, (uint8_t)(record_pending & ~PENDING_BIT));
  uint8_t flags = object_slot_flags_read(object);
  object_slot_flags_write(object, (uint8_t)(flags & ~ANIMATION_ENDED_BIT));
  c->d[0] = 0;
  if (!(flags & ANIMATION_ENDED_BIT)) {
    m68k_flags_move32(c, 0);
    CHARGE(56 + 140 + 28 + 140 + 70 + 112);
    m68k_rts(c);
    return;
  }

  m68k_flags_move32(c, 0);
  /* bclr leaves N, V and C from the moveq and sets Z from the old bit. */
  c->z = (uint8_t)((flags & ANIMATION_ENDED_BIT) == 0);
  CHARGE(56 + 140 + 28 + 140 + 56);

  SYNC(0x055E8A);
  hint_dma_pending_write(DMA_PENDING);
  uint8_t object_frame = object_slot_frame_read(object);
  uint8_t record_frame = tile_stream_record_frame_read(record);
  object_slot_frame_write(object, record_frame);
  tile_stream_record_frame_write(record, object_frame);
  uint16_t tile_index = (uint16_t)(object_slot_tile_base_read(object) & TILE_INDEX_MASK);
  c->d[1] = (c->d[1] & 0xFFFF0000u) | tile_index;
  tile_stream_record_tile_base_write(record, tile_index);
  record_pending = tile_stream_record_pending_read(record);
  tile_stream_record_pending_write(record, (uint8_t)(record_pending | PENDING_BIT));

  uint16_t doubled_frame = (uint16_t)(object_frame * 2);
  uint16_t row_offset = (uint16_t)(doubled_frame * 2);
  c->d[0] = row_offset;
  c->d[1] = 0;
  c->a[1] = level_upload_frame_table;
  /* X stays from the second add.w d0,d0; the moveq sets the rest. */
  m68k_flags_add16(c, doubled_frame, doubled_frame, row_offset);
  m68k_flags_move32(c, 0);
  CHARGE(112 + 84 + 84 + 84 + 84 + 84 + 56 + 84 + 140 + 28 + 28 + 28 + 84);

  SYNC(0x055EBE);
  uint32_t length = rd16(level_upload_frame_table + row_offset + level_upload_frame_row_length);
  uint32_t length_registers = LENGTH_REGISTERS | ((length & 0xFFu) << 16) | (length >> 8);
  tile_stream_record_length_registers_write(record, length_registers);
  c->d[0] = frame_decompress_buffer;
  c->a[1] = 0xFFFF0000u | hint_dma_block;
  /* X is the last bit the lsr.w #8 shifted out, a bit the lsl.l #8 had cleared. */
  c->x = 0;
  m68k_flags_move32(c, frame_decompress_buffer);

  CHARGE(98 + 112 + 168 + 154 + 28 + 112 + 112 + 84 + 56 + 84);
  m68k_jump_to(c, 0x006D58, 0x055EE2);
}
