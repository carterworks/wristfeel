#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"
#include "stage2.h"
#include "stage2_glue.h"

/*
 * GENERATED, never edited. Inputs of the generator, one per line of this function:
 *   SYNC entry          : the function address (functions.json)
 *   machine_shadow_...  : emitted into build/gen by the translator from the translated body of 015FC8 with every
 *                         memory write and the final RTS removed and INSN costs summed into a local; it sets the
 *                         dead flags exactly as the original and returns the path's cost (never committed: it is a
 *                         translation of ROM code)
 *   argument a0         : signature line "015FC8 object_step_against_motion a0=object -> d0.l=u8(result)"
 *   result d0           : liveness says d0 (all 32 bits) is live at exit and X N Z V C are dead
 *   CHARGE / m68k_rts   : exit kind rts (functions.json)
 */
void hand_015FC8(struct cpu *c)
{
  SYNC(0x015FC8);
  int64_t clocks = machine_shadow_015FC8(c);
  int8_t step = object_step_against_motion(c->a[0]);
  c->d[0] = (uint8_t)step;
  CHARGE(clocks);
  m68k_rts(c);
}
