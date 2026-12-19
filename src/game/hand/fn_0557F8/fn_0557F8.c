#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define WAIT_BIT 0x01u
#define PAL_NUMERATOR 5
#define PAL_DENOMINATOR 6

void hand_0557F8(struct cpu *c)
{
  SYNC(0x0557F8);

  uint32_t object = c->a[0];
  uint8_t frames_operand = rd8(c->a[2]);
  c->a[2] += 1;
  c->d[1] = frames_operand;
  uint8_t wait_flags = script_object_wait_flags_read(object);
  script_object_wait_flags_write(object, (uint8_t)(wait_flags | WAIT_BIT));

  int clocks = 0;
  if (!(wait_flags & WAIT_BIT)) {
    uint8_t pal = is_pal_read();
    m68k_flags_move8(c, pal);
    if (pal == 0) {
      CHARGE(70 + 28 + 56 + 140 + 56 + 84 + 70);
    } else {
      uint32_t scaled = PAL_NUMERATOR * (uint32_t)frames_operand;
      c->d[1] = scaled;
      m68k_flags_move32(c, scaled);
      unsigned extra = m68k_mulu_extra_cycles(PAL_NUMERATOR);
      CHARGE(70 + 28 + 56 + 140 + 56 + 84 + 84 + 294 + 7 * extra);

      SYNC(0x055B12);
      uint32_t dividend = c->d[1];
      unsigned divide = m68k_divu_cycles(dividend, PAL_DENOMINATOR);
      uint32_t quotient = dividend / PAL_DENOMINATOR;
      if (quotient <= 0xFFFFu) {
        c->d[1] = quotient | ((dividend % PAL_DENOMINATOR) << 16);
        m68k_flags_move16(c, quotient);
      } else {
        c->v = 1;
      }
      m68k_refresh_skip(c, 7 * (int64_t)divide);
      CHARGE(28 + 7 * divide);
    }

    SYNC(0x055B16);
    script_object_wait_frames_write(object, (uint16_t)c->d[1]);
    clocks += 84;
  } else {
    clocks += 70 + 28 + 56 + 140 + 70;
  }

  uint16_t frames = script_object_wait_frames_read(object);
  uint16_t frames_left = (uint16_t)(frames - 1);
  script_object_wait_frames_write(object, frames_left);
  m68k_flags_sub16(c, 1, frames, frames_left);
  if (!(frames_left & 0x8000u)) {
    /* The cursor is not saved, so the next frame runs this opcode again. */
    c->a[7] -= 4;
    wr32(c->a[7], script_object_update_addr);
    clocks += 112 + 56 + 140 + 112;
    CHARGE(clocks);
    m68k_rts(c);
    return;
  }
  uint8_t waiting = script_object_wait_flags_read(object);
  script_object_wait_flags_write(object, (uint8_t)(waiting & ~WAIT_BIT));
  /* bclr sets Z from the old bit; N, V, C and X stay from the subq. */
  c->z = (uint8_t)((waiting & WAIT_BIT) == 0);
  /* Pushing the continuation makes the rts resume the interpreter instead of returning. */
  c->a[7] -= 4;
  wr32(c->a[7], level_bytecode_continue_addr);
  clocks += 112 + 70 + 140 + 140 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
