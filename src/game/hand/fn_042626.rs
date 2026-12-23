use crate::prelude::*;

pub fn vdp_script_run_static(cpu: &Cpu) -> Next {
    cpu.sync(0x042626)?;

    cpu.a[1].set_long(VDP_STATIC_UPLOAD_SCRIPT);

    cpu.charge(84 + 84);
    cpu.jump(VDP_SCRIPT_RUN, 0x04262C)
}
