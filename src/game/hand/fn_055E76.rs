use crate::prelude::*;

const PENDING_BIT: u8 = 0x80;
const ANIMATION_ENDED_BIT: u8 = 0x04;
const DMA_PENDING: u8 = 0xFF;
const TILE_INDEX_MASK: u16 = 0x0FFF;
const LENGTH_REGISTERS: u32 = 0x9300_9400;

pub fn level_upload_frame_swap(cpu: &Cpu) -> Next {
    cpu.sync(0x055E76)?;

    let object = cpu.a[0].long();
    let record = short_address(LEVEL_UPLOAD_RECORDS);
    cpu.a[2].set_long(record);
    let record_pending = tile_stream_record::PENDING.read(record);
    tile_stream_record::PENDING.write(record, record_pending & !PENDING_BIT);
    let flags = object_slot::FLAGS.read(object);
    object_slot::FLAGS.write(object, flags & !ANIMATION_ENDED_BIT);
    cpu.d[0].set_long(0);
    cpu.flags_move(0u32);
    // bclr leaves N, V and C from the moveq and sets Z from the old bit.
    cpu.z.set(flags & ANIMATION_ENDED_BIT == 0);
    if flags & ANIMATION_ENDED_BIT == 0 {
        cpu.charge(56 + 140 + 28 + 140 + 70 + 112);
        return cpu.rts();
    }
    cpu.charge(56 + 140 + 28 + 140 + 56);

    cpu.sync(0x055E8A)?;
    HINT_DMA_PENDING.write(DMA_PENDING);
    let object_frame = object_slot::FRAME.read(object);
    let record_frame = tile_stream_record::FRAME.read(record);
    object_slot::FRAME.write(object, record_frame);
    tile_stream_record::FRAME.write(record, object_frame);
    let tile_index = object_slot::TILE_BASE.read(object) & TILE_INDEX_MASK;
    cpu.d[1].set_word(tile_index);
    tile_stream_record::TILE_BASE.write(record, tile_index);
    let record_pending = tile_stream_record::PENDING.read(record);
    tile_stream_record::PENDING.write(record, record_pending | PENDING_BIT);

    let doubled_frame = u16::from(object_frame) * 2;
    let row_offset = u32::from(doubled_frame) * 2;
    cpu.d[0].set_long(row_offset);
    cpu.d[1].set_long(0);
    cpu.a[1].set_long(LEVEL_UPLOAD_FRAME_TABLE);
    // X stays from the second add.w d0,d0; the moveq sets the rest.
    cpu.flags_add(doubled_frame, doubled_frame);
    cpu.flags_move(0u32);
    cpu.charge(112 + 84 + 84 + 84 + 84 + 84 + 56 + 84 + 140 + 28 + 28 + 28 + 84);

    cpu.sync(0x055EBE)?;
    let row = LEVEL_UPLOAD_FRAME_TABLE + row_offset;
    let length = u32::from(level_upload_frame_row::LENGTH.read(row));
    let length_registers = LENGTH_REGISTERS | (length & 0xFF) << 16 | length >> 8;
    tile_stream_record::LENGTH_REGISTERS.write(record, length_registers);
    cpu.d[0].set_long(FRAME_DECOMPRESS_BUFFER);
    cpu.a[1].set_long(short_address(HINT_DMA_BLOCK.address));
    // X is the last bit the lsr.w #8 shifted out, a bit the lsl.l #8 had cleared.
    cpu.x.set(false);
    cpu.flags_move(FRAME_DECOMPRESS_BUFFER);

    cpu.charge(98 + 112 + 168 + 154 + 28 + 112 + 112 + 84 + 56 + 84);
    cpu.jump(DMA_SOURCE_REGISTERS, 0x055EE2)
}
