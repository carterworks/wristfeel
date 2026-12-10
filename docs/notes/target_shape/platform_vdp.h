#ifndef PLATFORM_VDP_H
#define PLATFORM_VDP_H

#include <stdint.h>

/*
 * Stage-3 hardware interface (illustration). In the exact build each call is a generated stub: it charges the
 * caller's time since its previous sync point from the generated lump table (keyed by the caller's address and the
 * index of this hardware access within the call), runs the sync point of the original instruction (interrupts may
 * be taken there) and then performs the port write, so the hardware still sees the original instruction's time.
 */
void vdp_control_write(uint16_t word);

#endif
