#ifndef ORACLE_TIMING_VECTORS_H
#define ORACLE_TIMING_VECTORS_H

/* The timing vectors of docs/hw/timing_spec_2.md, run on the reference
   (vectors_ref.c) and on the rig's core with the rig's rules
   (vectors_rig.c).  Each vector is a few instructions in work RAM run from a
   given counter value with a given refresh deadline until the PC reaches
   `stop`; both sides print the same line format and must agree. */

#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define TV_TEST_PC 0xFF1000u
#define TV_HANDLER_PC 0xFF1800u
#define TV_DATA 0xFFA000u
#define TV_STACK 0xFF0E00u
#define TV_FAR_DEADLINE 0x20000000u
#define TV_MAX_VECTORS 512

struct tv {
  char name[48];
  uint16_t code[6];
  int code_len;
  uint16_t data[4];
  uint32_t d0, d1, d2;
  uint32_t start;
  uint32_t deadline_offset;
  uint16_t sr;
  int irq;
  uint32_t stop;
};

static struct tv tv_list[TV_MAX_VECTORS];
static int tv_count;

static struct tv *tv_add(const char *name, int code_len, const uint16_t *code)
{
  struct tv *v = &tv_list[tv_count++];
  memset(v, 0, sizeof *v);
  snprintf(v->name, sizeof v->name, "%s", name);
  memcpy(v->code, code, sizeof v->code[0] * (size_t)code_len);
  v->code_len = code_len;
  v->start = 700;
  v->deadline_offset = TV_FAR_DEADLINE;
  v->sr = 0x2700;
  v->d0 = 0x00010000u;
  v->d1 = 0x00000003u;
  v->stop = TV_TEST_PC + 2u * (unsigned)code_len;
  return v;
}

#define TV_CODE(...) (sizeof((uint16_t[]){ __VA_ARGS__ }) / sizeof(uint16_t)), (uint16_t[]){ __VA_ARGS__ }

static void tv_cost_groups(void)
{
  static const struct { const char *name; int len; uint16_t code[3]; } groups[] = {
    { "add.b_#,d0", 2, { 0xD03C, 0x0001 } },
    { "add.w_#,d0", 2, { 0xD07C, 0x0001 } },
    { "add.l_#,d0", 3, { 0xD0BC, 0x0000, 0x0001 } },
    { "add.l_d1,d0", 1, { 0xD081 } },
    { "add.l_a1,d0", 1, { 0xD089 } },
    { "adda.w_#,a0", 2, { 0xD0FC, 0x0001 } },
    { "adda.l_d1,a0", 1, { 0xD1C1 } },
    { "adda.l_a1,a0", 1, { 0xD1C9 } },
    { "addq.w_#1,a0", 1, { 0x5248 } },
    { "addq.l_#1,a0", 1, { 0x5288 } },
    { "subq.w_#1,a0", 1, { 0x5348 } },
    { "and.w_#,d0", 2, { 0xC07C, 0x0001 } },
    { "and.l_d1,d0", 1, { 0xC081 } },
    { "andi.l_#,d0", 3, { 0x0280, 0x0000, 0x0001 } },
    { "ori.l_#,d0", 3, { 0x0080, 0x0000, 0x0001 } },
    { "cmpi.l_#,d0", 3, { 0x0C80, 0x0000, 0x0001 } },
    { "or.w_#,d0", 2, { 0x807C, 0x0001 } },
    { "or.l_d1,d0", 1, { 0x8081 } },
    { "sub.w_#,d0", 2, { 0x907C, 0x0001 } },
    { "sub.l_d1,d0", 1, { 0x9081 } },
    { "sub.l_a1,d0", 1, { 0x9089 } },
    { "suba.w_#,a0", 2, { 0x90FC, 0x0001 } },
    { "suba.l_d1,a0", 1, { 0x91C1 } },
    { "cmp.l_d1,d0", 1, { 0xB081 } },
    { "tas_(a0)", 1, { 0x4AD0 } },
    { "tas_(a0)+", 1, { 0x4AD8 } },
    { "tas_-(a0)", 1, { 0x4AE0 } },
    { "tas_2(a0)", 2, { 0x4AE8, 0x0002 } },
    { "tas_2(a0,d2.w)", 2, { 0x4AF0, 0x2002 } },
    { "tas_abs.w", 2, { 0x4AF8, 0xA000 } },
    { "tas_abs.l", 3, { 0x4AF9, 0x00FF, 0xA000 } },
    { "tas_d0", 1, { 0x4AC0 } },
    { "move.w_d0,d1", 1, { 0x3200 } },
    { "chk.w_d1,d0_in_bounds", 1, { 0x4181 } },
    { "chk.w_(a0),d0_in_bounds", 1, { 0x4190 } },
  };
  for (unsigned i = 0; i < sizeof groups / sizeof groups[0]; i++)
    tv_add(groups[i].name, groups[i].len, groups[i].code);
  tv_add("trap_#0", TV_CODE(0x4E40))->stop = TV_HANDLER_PC;
  tv_add("trapv_no_trap", TV_CODE(0x4E76));
}

static void tv_bits(void)
{
  static const struct { const char *name; uint16_t op; } ops[] = {
    { "bchg", 0x0040 }, { "bclr", 0x0080 }, { "bset", 0x00C0 }, { "btst", 0x0000 },
  };
  static const uint32_t numbers[] = { 3, 15, 16, 19, 31, 35, 51, 0xFFFFFFF3u };
  char name[48];
  for (unsigned o = 0; o < 4; o++) {
    for (unsigned n = 0; n < sizeof numbers / sizeof numbers[0]; n++) {
      snprintf(name, sizeof name, "%s_#%u,d0", ops[o].name, numbers[n] & 0xFF);
      tv_add(name, TV_CODE((uint16_t)(0x0800 | ops[o].op), (uint16_t)(numbers[n] & 0xFF)));
      snprintf(name, sizeof name, "%s_d1=%08X,d0", ops[o].name, numbers[n]);
      struct tv *v = tv_add(name, TV_CODE((uint16_t)(0x0300 | ops[o].op)));
      v->d1 = numbers[n];
    }
  }
  struct tv *v = tv_add("bset_d1=19,(a0)", TV_CODE(0x03D0));
  v->d1 = 19;
  tv_add("bset_#19,(a0)", TV_CODE(0x08D0, 0x0013));
}

static void tv_multiply(void)
{
  static const uint16_t sources[] = {
    0, 1, 2, 3, 4, 5, 7, 0x10, 0xFF, 0x155, 0x5555, 0x7FFF, 0x8000, 0xAAAA, 0xFFFE, 0xFFFF,
  };
  char name[48];
  for (unsigned i = 0; i < sizeof sources / sizeof sources[0]; i++) {
    snprintf(name, sizeof name, "muls_d1=%04X", sources[i]);
    struct tv *v = tv_add(name, TV_CODE(0xC1C1));
    v->d1 = sources[i];
    snprintf(name, sizeof name, "mulu_d1=%04X", sources[i]);
    v = tv_add(name, TV_CODE(0xC0C1));
    v->d1 = sources[i];
  }
  tv_add("muls_#0155", TV_CODE(0xC1FC, 0x0155));
  struct tv *v = tv_add("muls_(a0)=0155", TV_CODE(0xC1D0));
  v->data[0] = 0x0155;
}

static const uint32_t tv_divu_pairs[][2] = {
  { 0x00000000, 0x0001 }, { 0x00000001, 0x0001 }, { 0x00000002, 0x0001 }, { 0x00000003, 0x0001 },
  { 0x0000000F, 0x0001 }, { 0x000000FF, 0x0001 }, { 0x00000100, 0x0001 }, { 0x0000FFFF, 0x0001 },
  { 0x00000000, 0x0002 }, { 0x00000001, 0x0002 }, { 0x0000FFFF, 0x0002 }, { 0x00010000, 0x0002 },
  { 0x00000000, 0x0003 }, { 0x00000000, 0xFFFF }, { 0x0000FFFF, 0xFFFF }, { 0x00010000, 0xFFFF },
  { 0x7FFFFFFF, 0xFFFF }, { 0x80000000, 0xFFFF }, { 0xFFFFFFFF, 0xFFFF }, { 0x12345678, 0x1000 },
  { 0x0000FFFF, 0x8000 }, { 0x00010000, 0x1234 }, { 0x00000006, 0x0003 }, { 0x0000000A, 0x0003 },
  { 0x00000064, 0x0003 }, { 0x00001000, 0x0007 }, { 0x12345678, 0x0003 }, { 0x00001234, 0x0000 },
};

static const uint32_t tv_divs_pairs[][2] = {
  { 0x00000000, 0x0001 }, { 0x00000001, 0x0001 }, { 0x00000002, 0x0001 }, { 0x00000003, 0x0001 },
  { 0x0000000F, 0x0001 }, { 0x000000FF, 0x0001 }, { 0x00000100, 0x0001 }, { 0x0000FFFF, 0x0001 },
  { 0x00000000, 0x0002 }, { 0x00000001, 0x0002 }, { 0x0000FFFF, 0x0002 }, { 0x00010000, 0x0002 },
  { 0x00000000, 0x0003 }, { 0x00000006, 0x0003 }, { 0x0000000A, 0x0003 }, { 0x00000064, 0x0003 },
  { 0x00001000, 0x0007 }, { 0x0000FFFF, 0xFFFF }, { 0x00010000, 0xFFFF }, { 0x7FFFFFFF, 0xFFFF },
  { 0x80000000, 0xFFFF }, { 0xFFFFFFFF, 0xFFFF }, { 0xFFFFFFF0, 0x0002 }, { 0x0000FFFF, 0x8000 },
  { 0x80000000, 0x0001 }, { 0x80000001, 0x0001 }, { 0x80000000, 0x0002 }, { 0x80000000, 0x0003 },
  { 0x80000000, 0x7FFF }, { 0x80000000, 0x8000 }, { 0x12345678, 0x0003 }, { 0xFFFF8000, 0x0001 },
  { 0xFFFFFFFF, 0x0001 }, { 0xFFFE0000, 0x0002 }, { 0x00001234, 0x0000 },
};

static void tv_divide(void)
{
  char name[48];
  for (unsigned i = 0; i < sizeof tv_divu_pairs / sizeof tv_divu_pairs[0]; i++) {
    snprintf(name, sizeof name, "divu_%08X/%04X", tv_divu_pairs[i][0], tv_divu_pairs[i][1]);
    struct tv *v = tv_add(name, TV_CODE(0x80C1));
    v->d0 = tv_divu_pairs[i][0];
    v->d1 = tv_divu_pairs[i][1];
    if (v->d1 == 0) v->stop = TV_HANDLER_PC;
  }
  for (unsigned i = 0; i < sizeof tv_divs_pairs / sizeof tv_divs_pairs[0]; i++) {
    snprintf(name, sizeof name, "divs_%08X/%04X", tv_divs_pairs[i][0], tv_divs_pairs[i][1]);
    struct tv *v = tv_add(name, TV_CODE(0x81C1));
    v->d0 = tv_divs_pairs[i][0];
    v->d1 = tv_divs_pairs[i][1];
    if (v->d1 == 0) v->stop = TV_HANDLER_PC;
  }
  static const struct { const char *name; int len; uint16_t code[3]; } forms[] = {
    { "(a0)", 1, { 0x00D0 } },
    { "(a0)+", 1, { 0x00D8 } },
    { "-(a0)", 1, { 0x00E0 } },
    { "2(a0)", 2, { 0x00E8, 0x0002 } },
    { "2(a0,d2.w)", 2, { 0x00F0, 0x2002 } },
    { "abs.w", 2, { 0x00F8, 0xA000 } },
    { "abs.l", 3, { 0x00F9, 0x00FF, 0xA000 } },
    { "#imm", 2, { 0x00FC, 0x1234 } },
  };
  for (unsigned f = 0; f < sizeof forms / sizeof forms[0]; f++) {
    for (int is_signed = 0; is_signed < 2; is_signed++) {
      for (int overflow = 0; overflow < 3; overflow++) {
        uint16_t code[3];
        memcpy(code, forms[f].code, sizeof code);
        code[0] |= is_signed ? 0x8100 : 0x8000;
        uint16_t divisor = overflow == 2 ? 0 : 0x1234;
        if (forms[f].len == 2 && code[0] == (is_signed ? 0x81FC : 0x80FC)) code[1] = divisor;
        snprintf(name, sizeof name, "%s_%s_%s", is_signed ? "divs" : "divu", forms[f].name,
                 overflow == 2 ? "zero" : overflow ? "overflow" : "ok");
        struct tv *v = tv_add(name, forms[f].len, code);
        v->d0 = overflow == 1 ? 0x12345678u : 0x00010000u;
        v->d2 = 0;
        for (int k = 0; k < 4; k++) v->data[k] = divisor;
        if (overflow == 2) v->stop = TV_HANDLER_PC;
      }
    }
  }
}

/* The refresh-skip test of 3.8: X is the data-dependent part; a deadline at
   S + X must be skipped, at S + X + 1 not, and at S + X + EA it tells whether
   the effective-address time is counted. */
static void tv_skip(void)
{
  static const struct {
    const char *name; int len; uint16_t code[3]; uint32_t d0, d1; uint32_t offsets[4];
  } cases[] = {
    { "movem.l_(a0),d3-d6", 2, { 0x4CD0, 0x0078 }, 0, 0, { 224, 225, 1, 0 } },
    { "movem.l_d3-d6,-(a7)", 2, { 0x48E7, 0x1E00 }, 0, 0, { 224, 225, 1, 0 } },
    { "movem.l_d3-d6,(a0)", 2, { 0x48D0, 0x0078 }, 0, 0, { 224, 225, 1, 0 } },
    { "movem.l_(a0),none", 2, { 0x4CD0, 0x0000 }, 0, 0, { 1, 0, 0, 0 } },
    { "movem.w_(a0),d3-d6", 2, { 0x4C90, 0x0078 }, 0, 0, { 112, 1, 0, 0 } },
    { "movem.l_(a0),d0-d7/a0-a6", 2, { 0x4CD0, 0x7FFF }, 0, 0, { 546, 840, 841, 0 } },
    { "lsl.w_d1,d0_5", 1, { 0xE368 }, 1, 5, { 70, 71, 1, 0 } },
    { "lsl.w_d1,d0_0", 1, { 0xE368 }, 1, 0, { 1, 0, 0, 0 } },
    { "lsl.w_d1,d0_69", 1, { 0xE368 }, 1, 69, { 70, 71, 0, 0 } },
    { "asr.l_d1,d0_63", 1, { 0xE2A0 }, 1, 63, { 882, 883, 0, 0 } },
    { "roxr.l_d1,d0_40", 1, { 0xE2B0 }, 1, 40, { 560, 561, 0, 0 } },
    { "roxl.b_d1,d0_9", 1, { 0xE330 }, 1, 9, { 126, 127, 0, 0 } },
    { "rol.w_d1,d0_17", 1, { 0xE378 }, 1, 17, { 238, 239, 0, 0 } },
    { "lsl.w_#5,d0", 1, { 0xEB48 }, 1, 0, { 70, 1, 0, 0 } },
    { "lsl.w_(a0)", 1, { 0xE3D0 }, 1, 0, { 1, 0, 0, 0 } },
    { "divu.w_d1,d0_ok", 1, { 0x80C1 }, 0x00010000, 0x1234, { 910, 911, 0, 0 } },
    { "divu.w_#,d0_ok", 2, { 0x80FC, 0x1234 }, 0x00010000, 0, { 910, 911, 938, 0 } },
    { "divu.w_(a0),d0_ok", 1, { 0x80D0 }, 0x00010000, 0, { 910, 911, 938, 0 } },
    { "divu.w_2(a0,d2),d0_ok", 2, { 0x80F0, 0x2002 }, 0x00010000, 0, { 910, 911, 980, 0 } },
    { "divu.w_d1,d0_overflow", 1, { 0x80C1 }, 0x12345678, 3, { 70, 1, 0, 0 } },
    { "divu.w_d1,d0_zero", 1, { 0x80C1 }, 0x12345678, 0, { 1, 266, 0, 0 } },
    { "divs.w_d1,d0_ok", 1, { 0x81C1 }, 0x00010000, 2, { 1036, 1037, 0, 0 } },
    { "divs.w_#,d0_ok", 2, { 0x81FC, 0x0002 }, 0x00010000, 0, { 1036, 1037, 1064, 0 } },
    { "divs.w_d1,d0_overflow", 1, { 0x81C1 }, 0x12345678, 3, { 112, 113, 1, 0 } },
    { "divs.w_d1,d0_overflow_neg", 1, { 0x81C1 }, 0x80000001, 1, { 126, 127, 0, 0 } },
    { "divs.w_d1,d0_min/-1", 1, { 0x81C1 }, 0x80000000, 0xFFFF, { 1078, 1079, 0, 0 } },
    { "divs.w_d1,d0_zero", 1, { 0x81C1 }, 0x12345678, 0, { 1, 266, 0, 0 } },
    { "muls.w_d1,d0", 1, { 0xC1C1 }, 0, 0x5555, { 1, 300, 0, 0 } },
  };
  char name[64];
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
    for (int k = 0; k < 4 && cases[i].offsets[k]; k++) {
      snprintf(name, sizeof name, "skip_%s@+%u", cases[i].name, cases[i].offsets[k]);
      struct tv *v = tv_add(name, cases[i].len, cases[i].code);
      v->d0 = cases[i].d0;
      v->d1 = cases[i].d1;
      v->d2 = 0;
      v->deadline_offset = cases[i].offsets[k];
      if ((cases[i].code[0] & 0xF000) == 0x8000 || (cases[i].code[0] & 0xF000) == 0xC000)
        for (int w = 0; w < 4; w++) v->data[w] = cases[i].code[0] == 0x81FC ? 2 : 0x1234;
      if (cases[i].d1 == 0 && (cases[i].code[0] & 0xF1FF) == 0x80C1) v->stop = TV_HANDLER_PC;
      if (cases[i].d1 == 0 && (cases[i].code[0] & 0xF1FF) == 0x81C1) v->stop = TV_HANDLER_PC;
    }
  }
  for (int regs = 15; regs <= 16; regs++) {
    snprintf(name, sizeof name, "skip_refresh_due_movem.l_%d_regs", regs);
    struct tv *v = tv_add(name, TV_CODE(0x4CD0, (uint16_t)(regs == 16 ? 0xFFFF : 0x7FFF)));
    v->deadline_offset = 0;
    v->stop = TV_TEST_PC + 4;
  }
}

static void tv_interrupts(void)
{
  char name[48];
  for (int level = 4; level <= 6; level += 2) {
    for (unsigned phase = 0; phase < 10; phase++) {
      snprintf(name, sizeof name, "int%d_boundary_start%u", level, 700 + 7 * phase);
      struct tv *v = tv_add(name, TV_CODE(0x4E71));
      v->start = 700 + 7 * phase;
      v->sr = 0x2000;
      v->irq = level;
      v->stop = TV_HANDLER_PC + 2;
    }
  }
  for (unsigned phase = 0; phase < 10; phase++) {
    snprintf(name, sizeof name, "int6_srwrite_start%u", 700 + 7 * phase);
    struct tv *v = tv_add(name, TV_CODE(0x46FC, 0x2500));
    v->start = 700 + 7 * phase;
    v->irq = 6;
    v->stop = TV_HANDLER_PC + 2;
  }
  static const uint32_t odd_starts[] = { 703, 704, 706, 707, 70000, 896033 };
  for (unsigned i = 0; i < sizeof odd_starts / sizeof odd_starts[0]; i++) {
    snprintf(name, sizeof name, "int6_boundary_start%u", odd_starts[i]);
    struct tv *v = tv_add(name, TV_CODE(0x4E71));
    v->start = odd_starts[i];
    v->sr = 0x2000;
    v->irq = 6;
    v->stop = TV_HANDLER_PC + 2;
  }
  struct tv *v = tv_add("int6_boundary_refresh_due", TV_CODE(0x4E71));
  v->sr = 0x2000;
  v->irq = 6;
  v->deadline_offset = 0;
  v->stop = TV_HANDLER_PC + 2;
  v = tv_add("int6_srwrite_refresh_due", TV_CODE(0x46FC, 0x2500));
  v->irq = 6;
  v->deadline_offset = 0;
  v->stop = TV_HANDLER_PC + 2;
  v = tv_add("int6_srwrite_refresh_due_s707", TV_CODE(0x46FC, 0x2500));
  v->start = 707;
  v->irq = 6;
  v->deadline_offset = 0;
  v->stop = TV_HANDLER_PC + 2;
  v = tv_add("int6_boundary_refresh_at_handler", TV_CODE(0x4E71));
  v->sr = 0x2000;
  v->irq = 6;
  v->deadline_offset = 300;
  v->stop = TV_HANDLER_PC + 2;
}

static void tv_build(void)
{
  tv_count = 0;
  tv_cost_groups();
  tv_bits();
  tv_multiply();
  tv_divide();
  tv_skip();
  tv_interrupts();
}

static void tv_print(FILE *out, const struct tv *v, uint32_t delta, uint32_t deadline_after,
                     uint32_t d0, uint16_t sr, uint32_t pc)
{
  fprintf(out, "%-44s delta=%u cpu=%u deadline=%+d d0=%08X sr=%04X pc=%06X\n", v->name, delta,
          delta / 7u, (int)(deadline_after - v->start), d0, sr, pc);
}

#endif
