#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"
#include "stage2.h"
#include "stage2_glue.h"

/*
 * GENERATED, never edited: the glue around player_grab_begin (01ECCC).
 *
 * Entry adapter. Translated code reaches 01ECCC through a jump table, so the entry stays a 68000 entry with its
 * sync point. Signature line "01ECCC player_grab_begin a0=player". Liveness: the registers live at 01ECCC's exit
 * (d1 d2 d5 d6 d7 a2) are produced by still-translated callees that player_grab_steer reaches, so the adapter
 * writes no result register.
 *
 * Call stub. Materialises the callee's live inputs (liveness GEN of 006474: d0.b, and a1, which 006474 only saves
 * and restores), charges the caller's time since its previous comparison point (a constant for 10 of the 18
 * segments of 01ECCC, the machine shadow for the 8 others), pushes the original return address and calls.
 * player_grab_begin is not reachable from the decompressor job, the only code whose frames an interrupt abandons
 * (review 0004), so an abandoned frame here is missing knowledge and traps.
 */
void hand_01ECCC(struct cpu *c)
{
  SYNC(0x01ECCC);
  stage2_enter(c, 0x01ECCC);
  player_grab_begin(c->a[0]);
  CHARGE(stage2_leave(c, 0x01ECCC));
  m68k_rts(c);
}

void sound_command_push_site(unsigned line, uint8_t command)
{
  struct cpu *c = &g_cpu;
  const struct stage2_site *site = stage2_site_01ECCC(line);
  c->d[0] = (c->d[0] & 0xFFFFFF00u) | command;
  CHARGE(stage2_segment_cost(c, site));
  if (!m68k_call(c, fn_006474, site->return_address))
    m68k_trap(c, site->return_address, "stage-2 frame abandoned by an interrupt");
}
