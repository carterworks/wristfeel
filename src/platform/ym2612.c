#include "ym2612.h"

#include <math.h>
#include <string.h>

static const double ym_pi = 3.14159265358979323846;

static const uint8_t kcode_top4[16] = {
  0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 3
};

/* Measured chip constant: detune in frequency-number LSBs, DT 0..3. */
static const int8_t detune_base[4][32] = {
  { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 },
  { 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2,
    2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 8, 8, 8 },
  { 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5,
    5, 6, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14, 16, 16, 16, 16 },
  { 2, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7,
    8, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 20, 22, 22, 22, 22 }
};

static const uint8_t rate_pattern[4][8] = {
  { 0, 1, 0, 1, 0, 1, 0, 1 },
  { 0, 1, 0, 1, 1, 1, 0, 1 },
  { 0, 1, 1, 1, 0, 1, 1, 1 },
  { 0, 1, 1, 1, 1, 1, 1, 1 }
};

static const uint8_t rate_fast_pattern[4][8] = {
  { 1, 1, 1, 1, 1, 1, 1, 1 },
  { 1, 1, 1, 2, 1, 1, 1, 2 },
  { 1, 2, 1, 2, 1, 2, 1, 2 },
  { 1, 2, 2, 2, 1, 2, 2, 2 }
};

static const uint8_t lfo_period[8] = { 108, 77, 71, 67, 62, 44, 8, 5 };
static const uint8_t am_shift[4] = { 8, 3, 1, 0 };

/* Register block offsets 0x0,0x4,0x8,0xC hold OP1, OP3, OP2, OP4. */
static const uint8_t slot_to_op[4] = { 0, 2, 1, 3 };

/* ym2612_spec.md 7.3 (MEASURED): per PMS and quarter-wave step, each of the
   top seven F-number bits contributes its weight shifted right by these two
   amounts (7 contributes nothing), scaled and truncated bit by bit. */
static const uint8_t pm_shift_a[8][8] = {
  { 7, 7, 7, 7, 7, 7, 7, 7 }, { 7, 7, 7, 7, 7, 7, 7, 7 },
  { 7, 7, 7, 7, 7, 7, 1, 1 }, { 7, 7, 7, 7, 1, 1, 1, 1 },
  { 7, 7, 7, 1, 1, 1, 1, 0 }, { 7, 7, 1, 1, 0, 0, 0, 0 },
  { 7, 7, 1, 1, 0, 0, 0, 0 }, { 7, 7, 1, 1, 0, 0, 0, 0 }
};
static const uint8_t pm_shift_b[8][8] = {
  { 7, 7, 7, 7, 7, 7, 7, 7 }, { 7, 7, 7, 7, 2, 2, 2, 2 },
  { 7, 7, 7, 2, 2, 2, 7, 7 }, { 7, 7, 2, 2, 7, 7, 2, 2 },
  { 7, 7, 2, 7, 7, 7, 2, 7 }, { 7, 7, 7, 2, 7, 7, 2, 1 },
  { 7, 7, 7, 2, 7, 7, 2, 1 }, { 7, 7, 7, 2, 7, 7, 2, 1 }
};

static int32_t asr(int32_t value, unsigned bits)
{
  return value >= 0 ? (value >> bits) : ~(~value >> bits);
}

static void step(struct ym2612 *ym, int32_t *left, int32_t *right);
static void timer_advance(struct ym2612 *ym, uint64_t target);

static uint64_t sample_of(uint64_t master_clock_time)
{
  return master_clock_time / YM2612_MCLK_PER_SAMPLE +
         (master_clock_time % YM2612_MCLK_PER_SAMPLE != 0);
}

static int16_t clamp16(int32_t value)
{
  if (value > 32767) return 32767;
  if (value < -32768) return -32768;
  return (int16_t)value;
}

static void build_tables(struct ym2612 *ym)
{
  int i, j, r, q;

  for (i = 0; i < 1024; i++) {
    double s = sin((2.0 * i + 1.0) * ym_pi / 1024.0);
    double a = -log2(fabs(s)) * 256.0;
    if (a < 0.0) a = 0.0;
    ym->logsin[i] = (int16_t)floor(a + 0.5);
  }
  /* ym2612_spec.md 4: a 12-bit mantissa rounded from 16 bits, then shifted
     per octave; the plain 2^(-q/256) curve differs by up to 2 LSB. */
  for (i = 0; i < 256; i++) {
    int32_t m = (int32_t)floor(65536.0 / pow(2.0, (i + 1) / 256.0)) >> 4;
    ym->expt[i] = (int16_t)(((m >> 1) + (m & 1)) << 2);
  }
  for (q = 256; q < 3328; q++) ym->expt[q] = (int16_t)(ym->expt[q & 255] >> (q >> 8));

  for (i = 0; i < 4; i++) {
    for (j = 0; j < 32; j++) {
      ym->detune[i][j] = detune_base[i][j];
      ym->detune[i + 4][j] = (int8_t)-detune_base[i][j];
    }
  }

  for (r = 0; r < 64; r++) {
    if (r < 48) {
      ym->eg_shift[r] = (uint8_t)(11 - (r >> 2));
      for (i = 0; i < 8; i++) ym->eg_inc[r][i] = rate_pattern[r & 3][i];
    } else if (r < 60) {
      unsigned scale = 1u << ((r - 48) >> 2);
      ym->eg_shift[r] = 0;
      for (i = 0; i < 8; i++)
        ym->eg_inc[r][i] = (uint8_t)(scale * rate_fast_pattern[r & 3][i]);
    } else {
      ym->eg_shift[r] = 0;
      for (i = 0; i < 8; i++) ym->eg_inc[r][i] = 8;
    }
  }

  for (r = 0; r < 8; r++) {
    for (j = 0; j < 128; j++) {
      for (i = 0; i < 8; i++) {
        int32_t value = 0;
        for (q = 0; q < 7; q++) {
          int32_t bit = j & (1 << q);
          int32_t part = (bit >> pm_shift_a[r][i]) + (bit >> pm_shift_b[r][i]);
          if (r > 5) part <<= r - 5;
          value += part >> 2;
        }
        ym->pm_table[r][j][i] = (int16_t)value;
      }
    }
  }
}

void ym2612_reset(struct ym2612 *ym)
{
  int ci, oi;

  memset(ym, 0, sizeof *ym);
  build_tables(ym);

  for (ci = 0; ci < YM2612_CHANNELS; ci++) {
    ym->chan[ci].pan = 0xC0;
    for (oi = 0; oi < YM2612_OPS; oi++) {
      ym->op[ci][oi].att = 1023;
      ym->op[ci][oi].state = YM2612_ENV_OFF;
    }
  }
  ym->am_value = 126;
  ym->dac_data = 128;
  ym->timer_a_reload = 1024;
  ym->timer_a_counter = 1024;
  ym->timer_b_reload = 4096;
  ym->timer_b_counter = 4096;
}

static void op_freq(const struct ym2612 *ym, unsigned ci, unsigned oi,
                    uint16_t *fnum, uint8_t *block)
{
  const struct ym2612_chan *ch = &ym->chan[ci];

  if (ci == 2 && ym->slot_mode) {
    unsigned slot = 3;
    switch (oi) {
      case 0: slot = 1; break;
      case 1: slot = 2; break;
      case 2: slot = 0; break;
      default: slot = 3; break;
    }
    if (slot < 3) {
      *fnum = ym->slot_fnum[slot];
      *block = ym->slot_block[slot];
      return;
    }
  }
  *fnum = ch->fnum;
  *block = ch->block;
}

static uint32_t op_kcode(const struct ym2612 *ym, unsigned ci, unsigned oi)
{
  uint16_t fnum;
  uint8_t block;

  op_freq(ym, ci, oi, &fnum, &block);
  return ((uint32_t)block << 2) | kcode_top4[(fnum >> 7) & 15];
}

/* ym2612_spec.md 7.3: 32 PM steps per LFO cycle; steps 8-15 mirror the
   quarter, steps 16-31 negate the first half. */
static int32_t pm_offset(const struct ym2612 *ym, uint16_t fnum, uint8_t pms)
{
  unsigned pm_step = (ym->lfo_step >> 2) & 31;
  unsigned quarter = (pm_step & 8) ? (pm_step & 7) ^ 7 : pm_step & 7;
  int32_t value = ym->pm_table[pms][fnum >> 4][quarter];

  return (pm_step & 16) ? -value : value;
}

static uint32_t op_increment(const struct ym2612 *ym, unsigned ci, unsigned oi)
{
  const struct ym2612_op *op = &ym->op[ci][oi];
  uint16_t fnum;
  uint8_t block;
  uint32_t value, phase, kcode, multiple;

  op_freq(ym, ci, oi, &fnum, &block);
  value = (uint32_t)fnum << 1;
  /* ym2612_spec.md 7.3 (MEASURED): the offset wraps within 12 bits without
     touching the block, and detune keeps the unmodulated key code. */
  if (ym->lfo_enable && ym->chan[ci].pms != 0)
    value = (value + (uint32_t)pm_offset(ym, fnum, ym->chan[ci].pms)) & 0xFFF;
  phase = (value << block) >> 2;

  kcode = ((uint32_t)block << 2) | kcode_top4[(fnum >> 7) & 15];
  phase = (phase + (uint32_t)ym->detune[op->dt][kcode]) & 0x1FFFF;

  multiple = op->mul == 0 ? 1u : 2u * op->mul;
  return (phase * multiple) >> 1;
}

/* ym2612_spec.md 3.6 (MEASURED): a shape segment ends when the attenuation
   reaches 0x200, and an inverted segment outputs (0x200 - att) & 0x3FF. */
#define SSG_END 0x200

static int ssg_inverted(const struct ym2612_op *op)
{
  return (op->ssg & 8) && op->state != YM2612_ENV_RELEASE && op->state != YM2612_ENV_OFF &&
         ((((op->ssg >> 2) & 1) ^ op->ssg_invert) & 1);
}

static int attack_is_instant(const struct ym2612_op *op, uint32_t kcode)
{
  return 2 * op->ar + (int)(kcode >> (3 - op->ksr)) >= 62;
}

static int32_t op_output(const struct ym2612 *ym, unsigned ci, unsigned oi, int32_t mod)
{
  const struct ym2612_op *op = &ym->op[ci][oi];
  const struct ym2612_chan *ch = &ym->chan[ci];
  uint32_t index;
  int32_t att, am, q;

  if (op->state == YM2612_ENV_OFF) return 0;

  index = ((op->phase >> 10) + (uint32_t)mod) & 0x3FF;
  att = op->att;
  if (ssg_inverted(op)) att = (SSG_END - att) & 0x3FF;

  am = op->am ? (ym->am_value >> am_shift[ch->ams]) : 0;
  q = 4 * (att + (int32_t)op->tl * 8 + am) + ym->logsin[index];
  if (q >= 3328) return 0;
  return (index & 0x200) ? -ym->expt[q] : ym->expt[q];
}

static int32_t carrier(int32_t value)
{
#if YM2612_LADDER
  return value & ~31;
#else
  return value;
#endif
}

static int32_t chan_calc(struct ym2612 *ym, unsigned ci)
{
  struct ym2612_chan *ch = &ym->chan[ci];
  int32_t o[4];
  uint32_t inc[4];
  int32_t out, fb = 0;
  unsigned i;

  for (i = 0; i < 4; i++) inc[i] = op_increment(ym, ci, i);
  if (ch->fb != 0) fb = asr(ch->fb_hist[0] + ch->fb_hist[1], 10 - ch->fb);

  switch (ch->algo) {
    case 0:
      o[0] = op_output(ym, ci, 0, fb);
      o[1] = op_output(ym, ci, 1, asr(o[0], 1));
      o[2] = op_output(ym, ci, 2, asr(ch->prev_op2, 1));
      o[3] = op_output(ym, ci, 3, asr(o[2], 1));
      out = carrier(o[3]);
      break;
    case 1:
      o[0] = op_output(ym, ci, 0, fb);
      o[1] = op_output(ym, ci, 1, 0);
      o[2] = op_output(ym, ci, 2, asr(ch->prev_op1_op2, 1));
      o[3] = op_output(ym, ci, 3, asr(o[2], 1));
      out = carrier(o[3]);
      break;
    case 2:
      o[0] = op_output(ym, ci, 0, fb);
      o[2] = op_output(ym, ci, 2, asr(ch->prev_op2, 1));
      o[1] = op_output(ym, ci, 1, 0);
      o[3] = op_output(ym, ci, 3, asr(o[2] + o[0], 1));
      out = carrier(o[3]);
      break;
    case 3:
      o[0] = op_output(ym, ci, 0, fb);
      o[2] = op_output(ym, ci, 2, 0);
      o[1] = op_output(ym, ci, 1, asr(o[0], 1));
      o[3] = op_output(ym, ci, 3, asr(ch->prev_op2 + o[2], 1));
      out = carrier(o[3]);
      break;
    case 4:
      o[0] = op_output(ym, ci, 0, fb);
      o[2] = op_output(ym, ci, 2, 0);
      o[1] = op_output(ym, ci, 1, asr(o[0], 1));
      o[3] = op_output(ym, ci, 3, asr(o[2], 1));
      out = carrier(o[1]) + carrier(o[3]);
      break;
    case 5:
      o[0] = op_output(ym, ci, 0, fb);
      o[2] = op_output(ym, ci, 2, asr(ch->fb_hist[0], 1));
      o[1] = op_output(ym, ci, 1, asr(o[0], 1));
      o[3] = op_output(ym, ci, 3, asr(o[0], 1));
      out = carrier(o[1]) + carrier(o[2]) + carrier(o[3]);
      break;
    case 6:
      o[0] = op_output(ym, ci, 0, fb);
      o[2] = op_output(ym, ci, 2, 0);
      o[1] = op_output(ym, ci, 1, asr(o[0], 1));
      o[3] = op_output(ym, ci, 3, 0);
      out = carrier(o[1]) + carrier(o[2]) + carrier(o[3]);
      break;
    default:
      o[0] = op_output(ym, ci, 0, fb);
      o[1] = op_output(ym, ci, 1, 0);
      o[2] = op_output(ym, ci, 2, 0);
      o[3] = op_output(ym, ci, 3, 0);
      out = carrier(o[0]) + carrier(o[1]) + carrier(o[2]) + carrier(o[3]);
      break;
  }

  ch->prev_op2 = o[1];
  ch->prev_op1_op2 = o[0] + o[1];
  ch->fb_hist[1] = ch->fb_hist[0];
  ch->fb_hist[0] = ch->algo == 7 ? carrier(o[0]) : o[0];
  for (i = 0; i < 4; i++) ym->op[ci][i].phase += inc[i];

  if (out > 8191) out = 8191;
  else if (out < -8192) out = -8192;
  return out;
}

static void ssg_prepare(struct ym2612 *ym, struct ym2612_op *op, uint32_t kcode)
{
  if (op->att < SSG_END) return;
  if (op->state == YM2612_ENV_RELEASE || op->state == YM2612_ENV_OFF) return;

  if (op->ssg & 1) {
    if (op->ssg & 2) op->ssg_invert = 1;
    if (op->state != YM2612_ENV_ATTACK && !ssg_inverted(op)) op->att = 0x3FF;
    return;
  }
  if (op->ssg & 2) op->ssg_invert ^= 1;
  else op->phase = 0;
  if (op->state == YM2612_ENV_ATTACK) return;
  if (attack_is_instant(op, kcode)) {
    op->att = 0;
    op->state = op->sl == 0 ? YM2612_ENV_SUSTAIN : YM2612_ENV_DECAY;
  } else {
    op->state = YM2612_ENV_ATTACK;
  }
  (void)ym;
}

static void op_env_update(struct ym2612 *ym, struct ym2612_op *op, uint32_t kcode)
{
  uint32_t rate, shift, inc;
  int32_t ksr = (int32_t)(kcode >> (3 - op->ksr));

  switch (op->state) {
    case YM2612_ENV_ATTACK:
      rate = 2u * op->ar;
      break;
    case YM2612_ENV_DECAY:
      rate = 2u * op->dr;
      break;
    case YM2612_ENV_SUSTAIN:
      rate = 2u * op->sr;
      break;
    case YM2612_ENV_RELEASE:
      rate = 4u * op->rr + 2u;
      break;
    default:
      return;
  }
  if (rate == 0) return;
  rate += (uint32_t)ksr;
  if (rate > 63) rate = 63;

  shift = ym->eg_shift[rate];
  if ((ym->eg_counter & ((1u << shift) - 1)) != 0) return;
  inc = ym->eg_inc[rate][(ym->eg_counter >> shift) & 7];
  if ((op->ssg & 8) && op->state != YM2612_ENV_ATTACK) {
    if (op->att >= SSG_END) return;
    inc *= 4;
  }

  switch (op->state) {
    case YM2612_ENV_ATTACK: {
      int32_t att = op->att + (((~op->att) * (int32_t)inc) >> 4);
      if (att <= 0) {
        op->att = 0;
        op->state = op->sl == 0 ? YM2612_ENV_SUSTAIN : YM2612_ENV_DECAY;
      } else {
        op->att = att;
      }
      break;
    }
    case YM2612_ENV_DECAY:
      op->att += (int32_t)inc;
      if (op->att >= (int32_t)(op->sl == 15 ? 992 : 32 * op->sl))
        op->state = YM2612_ENV_SUSTAIN;
      break;
    case YM2612_ENV_SUSTAIN:
      op->att += (int32_t)inc;
      if (op->att > 1023) op->att = 1023;
      break;
    default:
      op->att += (int32_t)inc;
      if (op->att >= ((op->ssg & 8) ? SSG_END : 1023)) {
        op->att = 1023;
        op->state = YM2612_ENV_OFF;
      }
      break;
  }
}

static void key_on(struct ym2612 *ym, unsigned ci, unsigned oi)
{
  struct ym2612_op *op = &ym->op[ci][oi];
  uint32_t kcode;

  if (op->keyed) return;
  op->keyed = 1;
  op->phase = 0;
  op->ssg_invert = 0;

  kcode = op_kcode(ym, ci, oi);
  if (attack_is_instant(op, kcode)) {
    op->att = 0;
    op->state = op->sl == 0 ? YM2612_ENV_SUSTAIN : YM2612_ENV_DECAY;
  } else if (op->att == 0) {
    op->state = op->sl == 0 ? YM2612_ENV_SUSTAIN : YM2612_ENV_DECAY;
  } else {
    op->state = YM2612_ENV_ATTACK;
  }
}

static void key_off(struct ym2612_op *op)
{
  if (!op->keyed) return;
  op->keyed = 0;
  if (op->state == YM2612_ENV_OFF || op->state == YM2612_ENV_RELEASE) return;
  if (ssg_inverted(op)) op->att = (SSG_END - op->att) & 0x3FF;
  op->state = YM2612_ENV_RELEASE;
}

static void csm_key(struct ym2612 *ym, int on)
{
  unsigned oi;

  for (oi = 0; oi < YM2612_OPS; oi++) {
    if (on) key_on(ym, 2, oi);
    else key_off(&ym->op[2][oi]);
  }
}

static void timer_tick(struct ym2612 *ym)
{
  if (ym->csm_keyed) {
    csm_key(ym, 0);
    ym->csm_keyed = 0;
  }
  if (ym->timer_mode & 1) {
    if (--ym->timer_a_counter == 0) {
      ym->timer_a_counter = ym->timer_a_reload;
      if (ym->timer_mode & 4) ym->timer_flags |= 1;
      if ((ym->timer_mode & 0xC0) == 0x80) {
        csm_key(ym, 1);
        ym->csm_keyed = 1;
      }
    }
  }
  if (ym->timer_mode & 2) {
    if (--ym->timer_b_counter == 0) {
      ym->timer_b_counter = ym->timer_b_reload;
      if (ym->timer_mode & 8) ym->timer_flags |= 2;
    }
  }
}

static void timer_advance(struct ym2612 *ym, uint64_t target)
{
  while (ym->timer_cursor < target) {
    timer_tick(ym);
    ym->timer_cursor++;
  }
}

static void timer_write(struct ym2612 *ym, uint8_t reg, uint8_t value, uint64_t sample)
{
  uint8_t old_mode = ym->timer_mode;

  timer_advance(ym, sample);

  switch (reg) {
    case 0x24:
      ym->timer_a_period =
          (uint16_t)((((uint16_t)value << 2) & 0x3FC) | (ym->timer_a_period & 3));
      ym->timer_a_reload = (uint16_t)(1024 - ym->timer_a_period);
      break;
    case 0x25:
      ym->timer_a_period = (uint16_t)((ym->timer_a_period & 0x3FC) | (value & 3));
      ym->timer_a_reload = (uint16_t)(1024 - ym->timer_a_period);
      break;
    case 0x26:
      ym->timer_b_period = value;
      ym->timer_b_reload = (uint16_t)((256 - value) * 16);
      break;
    default:
      ym->timer_mode = value;
      if ((value & 1) && !(old_mode & 1)) ym->timer_a_counter = ym->timer_a_reload;
      if ((value & 2) && !(old_mode & 2)) ym->timer_b_counter = ym->timer_b_reload;
      if (value & 0x10) ym->timer_flags &= (uint8_t)~1u;
      if (value & 0x20) ym->timer_flags &= (uint8_t)~2u;
      break;
  }
}

static void apply_register(struct ym2612 *ym, unsigned part, uint8_t reg, uint8_t value)
{
  unsigned ci, oi, n;

  if (reg == 0x27) {
    ym->slot_mode = (value & 0xC0) != 0;
    return;
  }
  if (reg == 0x22) {
    if (value & 8) {
      uint8_t rate = value & 7;
      if (!ym->lfo_enable || rate != ym->lfo_rate)
        ym->lfo_counter = lfo_period[rate];
      ym->lfo_enable = 1;
      ym->lfo_rate = rate;
    } else {
      ym->lfo_enable = 0;
      ym->lfo_rate = value & 7;
      ym->lfo_step = 0;
      ym->lfo_counter = 0;
      ym->am_value = 126;
    }
    return;
  }
  if (reg == 0x28) {
    unsigned key_part = (value >> 2) & 1;
    n = value & 3;
    if (n > 2) return;
    ci = key_part * 3 + n;
    for (oi = 0; oi < YM2612_OPS; oi++) {
      if (value & (1u << (4 + oi))) key_on(ym, ci, oi);
      else key_off(&ym->op[ci][oi]);
    }
    return;
  }
  if (reg == 0x2A) {
    if (part == 0) ym->dac_data = value;
    return;
  }
  if (reg == 0x2B) {
    if (part == 0) ym->dac_enable = (value >> 7) & 1;
    return;
  }
  if (reg >= 0x30 && reg <= 0x9F) {
    struct ym2612_op *op;
    n = reg & 3;
    if (n > 2) return;
    ci = part * 3 + n;
    op = &ym->op[ci][slot_to_op[(reg >> 2) & 3]];
    switch (reg & 0xF0) {
      case 0x30:
        op->dt = (value >> 4) & 7;
        op->mul = value & 15;
        break;
      case 0x40:
        op->tl = value & 0x7F;
        break;
      case 0x50:
        op->ksr = (value >> 6) & 3;
        op->ar = value & 0x1F;
        break;
      case 0x60:
        op->am = (value >> 7) & 1;
        op->dr = value & 0x1F;
        break;
      case 0x70:
        op->sr = value & 0x1F;
        break;
      case 0x80:
        op->sl = (value >> 4) & 15;
        op->rr = value & 15;
        break;
      default:
        op->ssg = value & 15;
        break;
    }
    return;
  }
  if (reg >= 0xA0 && reg <= 0xAF) {
    struct ym2612_chan *ch;
    n = reg & 3;
    if (reg < 0xA8) {
      if (n > 2) return;
      ch = &ym->chan[part * 3 + n];
      if (reg < 0xA4)
        ch->fnum = (uint16_t)((ch->fnum & 0x700) | value);
      else {
        ch->fnum = (uint16_t)((ch->fnum & 0xFF) | ((uint16_t)(value & 7) << 8));
        ch->block = (uint8_t)((value >> 3) & 7);
      }
    } else if (part == 0) {
      if (reg < 0xAB) {
        unsigned slot = reg - 0xA8;
        ym->slot_fnum[slot] =
            (uint16_t)(((uint16_t)(ym->slot_high & 7) << 8) | value);
        ym->slot_block[slot] = (uint8_t)((ym->slot_high >> 3) & 7);
      } else if (reg <= 0xAE) {
        ym->slot_high = value & 0x3F;
      }
    }
    return;
  }
  if (reg >= 0xB0 && reg <= 0xB6) {
    struct ym2612_chan *ch;
    n = reg & 3;
    if (n > 2) return;
    ch = &ym->chan[part * 3 + n];
    if (reg < 0xB4) {
      ch->fb = (value >> 3) & 7;
      ch->algo = value & 7;
    } else {
      ch->pan = value & 0xC0;
      ch->ams = (value >> 4) & 3;
      ch->pms = value & 7;
    }
  }
}

static void synth_one(struct ym2612 *ym, int32_t *left, int32_t *right,
                      int16_t *stereo_out)
{
  step(ym, left, right);
  timer_advance(ym, ym->next_sample + 1);
  if (stereo_out != NULL) {
    stereo_out[0] = clamp16(*left);
    stereo_out[1] = clamp16(*right);
  }
  ym->next_sample++;
}

static void pending_push(struct ym2612 *ym, int16_t left, int16_t right)
{
  uint32_t slot = (ym->pending_head + ym->pending_count) &
                  (YM2612_PENDING_SAMPLES - 1);

  ym->pending[2 * slot] = left;
  ym->pending[2 * slot + 1] = right;
  ym->pending_count++;
}

static int16_t pending_pop(struct ym2612 *ym, unsigned side)
{
  int16_t value = ym->pending[2 * ym->pending_head + side];

  if (side == 1) {
    ym->pending_head = (ym->pending_head + 1) & (YM2612_PENDING_SAMPLES - 1);
    ym->pending_count--;
  }
  return value;
}

static void synth_to(struct ym2612 *ym, uint64_t target)
{
  int32_t left, right;

  while (ym->next_sample < target) {
    if (ym->pending_count == YM2612_PENDING_SAMPLES) {
      ym->pending_head = (ym->pending_head + 1) & (YM2612_PENDING_SAMPLES - 1);
      ym->pending_count--;
      ym->dropped_samples++;
    }
    synth_one(ym, &left, &right, NULL);
    pending_push(ym, clamp16(left), clamp16(right));
  }
}

void ym2612_write(struct ym2612 *ym, unsigned port, uint8_t value,
                  uint64_t master_clock_time)
{
  uint64_t sample;

  if (port > 3) return;
  sample = sample_of(master_clock_time);
  if (sample > ym->next_sample) synth_to(ym, sample);
  if (sample < ym->next_sample) sample = ym->next_sample;

  if ((port & 1) == 0) {
    ym->address = value;
    ym->address_part = (uint8_t)(port >> 1);
    return;
  }
#if YM2612_BUSY_VECTORS
  ym->busy_until = ym2612_busy_until_samples(master_clock_time);
#else
  ym->busy_until = ym2612_busy_until(master_clock_time);
#endif
  /* ym2612_spec.md 1.1: one address latch serves both data ports, and the
     part comes from the address port that set it; part 1 has no 0x2X block. */
  if (ym->address_part == 1 && ym->address < 0x30) return;
  if (ym->address >= 0x24 && ym->address <= 0x27)
    timer_write(ym, ym->address, value, sample);
  apply_register(ym, ym->address_part, ym->address, value);
}

uint8_t ym2612_read_status(struct ym2612 *ym, uint64_t master_clock_time)
{
  uint64_t sample = sample_of(master_clock_time);

  if (sample > ym->next_sample) synth_to(ym, sample);
  timer_advance(ym, sample);
  return (uint8_t)((ym->timer_flags & 3) |
                   (master_clock_time < ym->busy_until ? 0x80 : 0));
}

static void mix(int32_t sum, uint8_t pan, int32_t *left, int32_t *right)
{
#if YM2612_LADDER
  *left += sum >= 0 ? 128 : ((pan & 0x80) ? -96 : -128);
  *right += sum >= 0 ? 128 : ((pan & 0x40) ? -96 : -128);
  if (pan & 0x80) *left += sum;
  if (pan & 0x40) *right += sum;
#else
  if (pan & 0x80) *left += sum;
  if (pan & 0x40) *right += sum;
#endif
}

static void step(struct ym2612 *ym, int32_t *left, int32_t *right)
{
  int32_t l = 0, r = 0;
  unsigned ci, oi;
  int dac = ym->dac_enable;

  for (ci = 0; ci < YM2612_CHANNELS; ci++) {
    if (ci == 5 && dac) continue;
    for (oi = 0; oi < YM2612_OPS; oi++)
      if (ym->op[ci][oi].ssg & 8) ssg_prepare(ym, &ym->op[ci][oi], op_kcode(ym, ci, oi));
  }

  for (ci = 0; ci < YM2612_CHANNELS; ci++) {
    int32_t sum;
    if (ci == 5 && dac) sum = ((int32_t)ym->dac_data - 128) * 64;
    else sum = chan_calc(ym, ci);
    mix(sum, ym->chan[ci].pan, &l, &r);
  }

  if (ym->lfo_enable && --ym->lfo_counter == 0) {
    ym->lfo_counter = lfo_period[ym->lfo_rate];
    ym->lfo_step = (uint8_t)((ym->lfo_step + 1) & 127);
    ym->am_value = ym->lfo_step < 64 ? (int16_t)((ym->lfo_step ^ 63) * 2)
                                     : (int16_t)((ym->lfo_step & 63) * 2);
  }

  if (++ym->eg_phase >= 3) {
    ym->eg_phase = 0;
    if (++ym->eg_counter > 4095) ym->eg_counter = 1;
    for (ci = 0; ci < YM2612_CHANNELS; ci++) {
      if (ci == 5 && dac) continue;
      for (oi = 0; oi < YM2612_OPS; oi++)
        op_env_update(ym, &ym->op[ci][oi], op_kcode(ym, ci, oi));
    }
  }

  *left = l;
  *right = r;
}

size_t ym2612_run_until(struct ym2612 *ym, uint64_t master_clock_time,
                        int16_t *stereo_out, size_t capacity)
{
  uint64_t target = sample_of(master_clock_time);
  size_t count = 0;

  while (count < capacity && ym->pending_count != 0 &&
         ym->next_sample - ym->pending_count < target) {
    if (stereo_out != NULL) {
      stereo_out[2 * count] = pending_pop(ym, 0);
      stereo_out[2 * count + 1] = pending_pop(ym, 1);
    } else {
      pending_pop(ym, 0);
      pending_pop(ym, 1);
    }
    count++;
  }
  while (count < capacity && ym->next_sample < target) {
    int32_t l, r;

    synth_one(ym, &l, &r, stereo_out != NULL ? stereo_out + 2 * count : NULL);
    count++;
  }
  return count;
}

uint64_t ym2612_busy_until(uint64_t master_clock_time)
{
  return ((master_clock_time + 41) / 42) * 42 + 1344;
}

uint64_t ym2612_busy_until_samples(uint64_t master_clock_time)
{
  return (sample_of(master_clock_time) + 32) * YM2612_MCLK_PER_SAMPLE;
}
