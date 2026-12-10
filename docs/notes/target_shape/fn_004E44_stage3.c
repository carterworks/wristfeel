#include "names.h"
#include "platform_vdp.h"

#define VDP_REGISTER_COUNT 19

void vdp_write_register_shadow(void)
{
  for (int index = 0; index < VDP_REGISTER_COUNT; index++)
    vdp_control_write(rd16(vdp_register_shadow + 2u * (uint32_t)index));
}
