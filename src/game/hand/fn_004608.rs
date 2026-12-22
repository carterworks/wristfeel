use crate::prelude::*;

const TILE_SHIFT: u8 = 5;

pub fn vdp_set_vram_address_tiles(cpu: &Cpu) -> Next {
    cpu.sync(0x004608)?;
    let tile = cpu.d[0].word();
    let address = tile << TILE_SHIFT;
    cpu.d[0].set_word(address);
    cpu.flags_move(address);
    // asl: X and C take the last bit shifted out, V is set when the bits shifted through the sign
    // differ.
    let is_carried = tile >> 11 & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    cpu.v.set(tile & 0xFC00 != 0 && tile & 0xFC00 != 0xFC00);
    cpu.charge(42 + 70);
    cpu.jump(VDP_SET_VRAM_ADDRESS_WORD, 0x004608)
}
