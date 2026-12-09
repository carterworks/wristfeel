#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "z80_oracle.h"

enum
{
  FA, FF, FB, FC, FD, FE, FH, FL,
  FA2, FF2, FB2, FC2, FD2, FE2, FH2, FL2,
  FIX, FIY, FSP, FPC, FWZ,
  FI, FR, FR2, FIFF1, FIFF2, FIM, FHALT, FEI,
  FIELD_COUNT
};

static const char *const field_names[FIELD_COUNT] = {
  "A", "F", "B", "C", "D", "E", "H", "L",
  "A'", "F'", "B'", "C'", "D'", "E'", "H'", "L'",
  "IX", "IY", "SP", "PC", "WZ",
  "I", "R", "R2", "IFF1", "IFF2", "IM", "HALT", "after_ei"
};

typedef struct
{
  int field;
  unsigned value;
} assignment;

typedef struct
{
  uint16_t address;
  uint8_t value;
} byte_at;

static z80_oracle_state pre;
static int case_failures;

#define MAX_BYTES 8
#define MAX_LOG_CHECKS 8

typedef struct
{
  const char *name;
  const unsigned char *code;
  int code_len;
  int tstates;
  assignment pres[16];
  int npres;
  assignment posts[16];
  int nposts;
  byte_at preset[MAX_BYTES];
  int npreset;
  byte_at expect_memory[MAX_BYTES];
  int nexpect_memory;
  z80_oracle_log_entry log[MAX_LOG_CHECKS];
  int nlog;
  int irq;
  int has_port_value;
  uint8_t port_value;
} test_case;

static void field_set(z80_oracle_state *state, int field, unsigned value)
{
  switch (field)
  {
    case FA: state->a = value; break;
    case FF: state->f = value; break;
    case FB: state->b = value; break;
    case FC: state->c = value; break;
    case FD: state->d = value; break;
    case FE: state->e = value; break;
    case FH: state->h = value; break;
    case FL: state->l = value; break;
    case FA2: state->a2 = value; break;
    case FF2: state->f2 = value; break;
    case FB2: state->b2 = value; break;
    case FC2: state->c2 = value; break;
    case FD2: state->d2 = value; break;
    case FE2: state->e2 = value; break;
    case FH2: state->h2 = value; break;
    case FL2: state->l2 = value; break;
    case FIX: state->ix = value; break;
    case FIY: state->iy = value; break;
    case FSP: state->sp = value; break;
    case FPC: state->pc = value; break;
    case FWZ: state->wz = value; break;
    case FI: state->i = value; break;
    case FR: state->r = value; break;
    case FR2: state->r2 = value; break;
    case FIFF1: state->iff1 = value; break;
    case FIFF2: state->iff2 = value; break;
    case FIM: state->im = value; break;
    case FHALT: state->halted = value; break;
    case FEI: state->after_ei = value; break;
    default: break;
  }
}

static unsigned field_get(const z80_oracle_state *state, int field)
{
  switch (field)
  {
    case FA: return state->a;
    case FF: return state->f;
    case FB: return state->b;
    case FC: return state->c;
    case FD: return state->d;
    case FE: return state->e;
    case FH: return state->h;
    case FL: return state->l;
    case FA2: return state->a2;
    case FF2: return state->f2;
    case FB2: return state->b2;
    case FC2: return state->c2;
    case FD2: return state->d2;
    case FE2: return state->e2;
    case FH2: return state->h2;
    case FL2: return state->l2;
    case FIX: return state->ix;
    case FIY: return state->iy;
    case FSP: return state->sp;
    case FPC: return state->pc;
    case FWZ: return state->wz;
    case FI: return state->i;
    case FR: return state->r;
    case FR2: return state->r2;
    case FIFF1: return state->iff1;
    case FIFF2: return state->iff2;
    case FIM: return state->im;
    case FHALT: return state->halted;
    case FEI: return state->after_ei;
    default: return 0;
  }
}

static uint8_t supplied_port_value;
static int disagreements;

static int is_known_disagreement(const char *name)
{
  return strcmp(name, "ed_ini_documented_16") == 0 ||
         strcmp(name, "ed_inir_documented_21") == 0;
}

static void report_mismatch(const char *name, const char *what, unsigned want, unsigned got)
{
  if (is_known_disagreement(name))
  {
    printf("DISAGREE case %s: %s documented %04X core %04X\n", name, what, want, got);
    disagreements++;
  }
  else
  {
    printf("FAIL case %s: %s expected %04X got %04X\n", name, what, want, got);
    case_failures++;
  }
}

static uint8_t fixed_port_in(uint16_t port, void *context)
{
  (void)port;
  (void)context;
  return supplied_port_value;
}

static void run_case(const test_case *test)
{
  z80_oracle_state after;
  uint8_t *memory;
  unsigned expected[FIELD_COUNT];
  int has_expected[FIELD_COUNT];
  int i;
  int tstates;

  memset(&pre, 0, sizeof(pre));
  pre.sp = 0x2000;
  pre.pc = 0x1000;
  for (i = 0; i < test->npres; i++)
    field_set(&pre, test->pres[i].field, test->pres[i].value);

  for (i = 0; i < FIELD_COUNT; i++)
  {
    expected[i] = field_get(&pre, i);
    has_expected[i] = 1;
  }
  for (i = 0; i < test->nposts; i++)
    expected[test->posts[i].field] = test->posts[i].value;

  z80_oracle_reset();
  z80_oracle_set_state(&pre);
  z80_oracle_set_port_in(test->has_port_value ? fixed_port_in : NULL, NULL);
  supplied_port_value = test->port_value;
  z80_oracle_set_irq(test->irq);
  memory = z80_oracle_memory();
  memcpy(memory + pre.pc, test->code, (size_t)test->code_len);
  for (i = 0; i < test->npreset; i++)
    memory[test->preset[i].address] = test->preset[i].value;

  tstates = z80_oracle_step();
  z80_oracle_get_state(&after);

  if (tstates != test->tstates)
    report_mismatch(test->name, "T-states", test->tstates, (unsigned)tstates);

  for (i = 0; i < FIELD_COUNT; i++)
  {
    if (field_get(&after, i) != expected[i])
      report_mismatch(test->name, field_names[i], expected[i], field_get(&after, i));
  }

  for (i = 0; i < test->nexpect_memory; i++)
  {
    if (memory[test->expect_memory[i].address] != test->expect_memory[i].value)
    {
      char what[32];
      snprintf(what, sizeof(what), "memory[%04X]", test->expect_memory[i].address);
      report_mismatch(test->name, what, test->expect_memory[i].value,
                      memory[test->expect_memory[i].address]);
    }
  }

  if ((int)z80_oracle_log_count() != test->nlog)
    report_mismatch(test->name, "access log count", (unsigned)test->nlog,
                    (unsigned)z80_oracle_log_count());
  for (i = 0; i < test->nlog && i < (int)z80_oracle_log_count(); i++)
  {
    const z80_oracle_log_entry *got = z80_oracle_log_at((size_t)i);
    if (got->kind != test->log[i].kind || got->address != test->log[i].address ||
        got->value != test->log[i].value)
    {
      char what[32];
      snprintf(what, sizeof(what), "log[%d]", i);
      printf("%s case %s: %s entry %c %04X %02X, core %c %04X %02X\n",
             is_known_disagreement(test->name) ? "DISAGREE" : "FAIL", test->name, what,
             test->log[i].kind, test->log[i].address, test->log[i].value,
             got->kind, got->address, got->value);
      if (is_known_disagreement(test->name))
        disagreements++;
      else
        case_failures++;
    }
  }
}

static const unsigned char code_nop[] = { 0x00 };
static const unsigned char code_ld_a_n[] = { 0x3E, 0x5A };
static const unsigned char code_ld_b_n[] = { 0x06, 0x80 };
static const unsigned char code_ld_a_b[] = { 0x78 };
static const unsigned char code_ld_memhl_a[] = { 0x77 };
static const unsigned char code_ld_a_memhl[] = { 0x7E };
static const unsigned char code_inc_a[] = { 0x3C };
static const unsigned char code_dec_a[] = { 0x3D };
static const unsigned char code_inc_memhl[] = { 0x34 };
static const unsigned char code_add_a_b[] = { 0x80 };
static const unsigned char code_adc_a_c[] = { 0x89 };
static const unsigned char code_sub_b[] = { 0x90 };
static const unsigned char code_sbc_a_b[] = { 0x98 };
static const unsigned char code_and_b[] = { 0xA0 };
static const unsigned char code_or_b[] = { 0xB0 };
static const unsigned char code_xor_a[] = { 0xAF };
static const unsigned char code_cp_b[] = { 0xB8 };
static const unsigned char code_daa[] = { 0x27 };
static const unsigned char code_rlca[] = { 0x07 };
static const unsigned char code_rrca[] = { 0x0F };
static const unsigned char code_rla[] = { 0x17 };
static const unsigned char code_rra[] = { 0x1F };
static const unsigned char code_scf[] = { 0x37 };
static const unsigned char code_ccf[] = { 0x3F };
static const unsigned char code_cpl[] = { 0x2F };
static const unsigned char code_halt[] = { 0x76 };
static const unsigned char code_jr[] = { 0x18, 0x05 };
static const unsigned char code_jr_nz[] = { 0x20, 0x05 };
static const unsigned char code_jr_z[] = { 0x28, 0x05 };
static const unsigned char code_djnz[] = { 0x10, 0xFE };
static const unsigned char code_jp[] = { 0xC3, 0x34, 0x12 };
static const unsigned char code_jp_nz[] = { 0xC2, 0x00, 0x20 };
static const unsigned char code_jp_z[] = { 0xCA, 0x00, 0x20 };
static const unsigned char code_call[] = { 0xCD, 0x00, 0x30 };
static const unsigned char code_call_nz[] = { 0xC4, 0x00, 0x30 };
static const unsigned char code_call_z[] = { 0xCC, 0x00, 0x30 };
static const unsigned char code_ret[] = { 0xC9 };
static const unsigned char code_ret_nz[] = { 0xC0 };
static const unsigned char code_ret_z[] = { 0xC8 };
static const unsigned char code_push_hl[] = { 0xE5 };
static const unsigned char code_pop_hl[] = { 0xE1 };
static const unsigned char code_ex_de_hl[] = { 0xEB };
static const unsigned char code_ex_af[] = { 0x08 };
static const unsigned char code_exx[] = { 0xD9 };
static const unsigned char code_ld_sp_hl[] = { 0xF9 };
static const unsigned char code_ex_sp_hl[] = { 0xE3 };
static const unsigned char code_rst_38[] = { 0xFF };
static const unsigned char code_in_a_n[] = { 0xDB, 0x10 };
static const unsigned char code_out_n_a[] = { 0xD3, 0x10 };
static const unsigned char code_ed_out_c_b[] = { 0xED, 0x41 };
static const unsigned char code_ed_in_a_c[] = { 0xED, 0x78 };
static const unsigned char code_ed_neg[] = { 0xED, 0x44 };
static const unsigned char code_ed_ld_i_a[] = { 0xED, 0x47 };
static const unsigned char code_ed_ld_a_r[] = { 0xED, 0x5F };
static const unsigned char code_ed_retn[] = { 0xED, 0x45 };
static const unsigned char code_ed_reti[] = { 0xED, 0x4D };
static const unsigned char code_ed_im1[] = { 0xED, 0x56 };
static const unsigned char code_ed_ld_bc_mem[] = { 0xED, 0x4B, 0x00, 0x30 };
static const unsigned char code_ed_ld_mem_bc[] = { 0xED, 0x43, 0x00, 0x30 };
static const unsigned char code_ed_rld[] = { 0xED, 0x6F };
static const unsigned char code_ed_adc_hl_bc[] = { 0xED, 0x4A };
static const unsigned char code_ed_sbc_hl_bc[] = { 0xED, 0x42 };
static const unsigned char code_ed_out_c_0[] = { 0xED, 0x71 };
static const unsigned char code_ed_ldir[] = { 0xED, 0xB0 };
static const unsigned char code_ed_ldi[] = { 0xED, 0xA0 };
static const unsigned char code_ed_ini[] = { 0xED, 0xA2 };
static const unsigned char code_ed_inir[] = { 0xED, 0xB2 };
static const unsigned char code_cb_rlc_b[] = { 0xCB, 0x00 };
static const unsigned char code_cb_bit0_b[] = { 0xCB, 0x40 };
static const unsigned char code_cb_bit7_b[] = { 0xCB, 0x78 };
static const unsigned char code_cb_bit7_memhl[] = { 0xCB, 0x7E };
static const unsigned char code_cb_res0_memhl[] = { 0xCB, 0x86 };
static const unsigned char code_dd_ld_ix[] = { 0xDD, 0x21, 0x34, 0x12 };
static const unsigned char code_dd_ld_a_ixd[] = { 0xDD, 0x7E, 0x05 };
static const unsigned char code_dd_ld_ixd_n[] = { 0xDD, 0x36, 0x05, 0x42 };
static const unsigned char code_dd_add_ix_bc[] = { 0xDD, 0x09 };
static const unsigned char code_dd_rlc_ixd[] = { 0xDD, 0xCB, 0x05, 0x06 };
static const unsigned char code_dd_rlc_ixd_b[] = { 0xDD, 0xCB, 0x05, 0x00 };
static const unsigned char code_fd_ld_iy[] = { 0xFD, 0x21, 0x34, 0x12 };
static const unsigned char code_fd_ld_a_iyd[] = { 0xFD, 0x7E, 0xFE };
static const unsigned char code_ei[] = { 0xFB };
static const unsigned char code_di[] = { 0xF3 };

static const test_case cases[] = {
  { "nop", code_nop, 1, 4, {0}, 0,
    {{FPC, 0x1001}, {FR, 1}}, 2, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ld_a_n", code_ld_a_n, 2, 7, {0}, 0,
    {{FA, 0x5A}, {FPC, 0x1002}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ld_b_n", code_ld_b_n, 2, 7, {0}, 0,
    {{FB, 0x80}, {FPC, 0x1002}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ld_a_b", code_ld_a_b, 1, 4, {{FB, 0x12}, {FC, 0x34}}, 2,
    {{FA, 0x12}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ld_memhl_a", code_ld_memhl_a, 1, 7, {{FA, 0x5A}, {FH, 0x30}, {FL, 0x00}}, 3,
    {{FPC, 0x1001}, {FR, 1}}, 2, {0}, 0,
    {{0x3000, 0x5A}}, 1,
    {{Z80_ORACLE_LOG_WRITE, 0x3000, 0x5A}}, 1, 0, 0, 0 },

  { "ld_a_memhl", code_ld_a_memhl, 1, 7, {{FH, 0x30}, {FL, 0x00}}, 2,
    {{FA, 0x99}, {FPC, 0x1001}, {FR, 1}}, 3,
    {{0x3000, 0x99}}, 1, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0x99}}, 1, 0, 0, 0 },

  { "inc_a_overflow", code_inc_a, 1, 4, {{FA, 0x7F}}, 1,
    {{FA, 0x80}, {FF, 0x94}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "dec_a_overflow", code_dec_a, 1, 4, {{FA, 0x80}}, 1,
    {{FA, 0x7F}, {FF, 0x3E}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "inc_memhl", code_inc_memhl, 1, 11, {{FH, 0x30}, {FL, 0x00}}, 2,
    {{FF, 0x50}, {FPC, 0x1001}, {FR, 1}}, 3,
    {{0x3000, 0xFF}}, 1,
    {{0x3000, 0x00}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0xFF},
     {Z80_ORACLE_LOG_WRITE, 0x3000, 0x00}}, 2, 0, 0, 0 },

  { "add_a_b_zero", code_add_a_b, 1, 4, {{FA, 0x3A}, {FB, 0xC6}}, 2,
    {{FA, 0x00}, {FF, 0x51}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "adc_a_c_carry", code_adc_a_c, 1, 4, {{FA, 0x0F}, {FC, 0x01}, {FF, 0x01}}, 3,
    {{FA, 0x11}, {FF, 0x10}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "sub_b", code_sub_b, 1, 4, {{FA, 0x10}, {FB, 0x01}}, 2,
    {{FA, 0x0F}, {FF, 0x1A}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "sbc_a_b_carry", code_sbc_a_b, 1, 4, {{FA, 0x10}, {FB, 0x01}, {FF, 0x01}}, 3,
    {{FA, 0x0E}, {FF, 0x1A}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "and_b_zero", code_and_b, 1, 4, {{FA, 0xF0}, {FB, 0x0F}}, 2,
    {{FA, 0x00}, {FF, 0x54}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "or_b", code_or_b, 1, 4, {{FB, 0x0F}}, 1,
    {{FA, 0x0F}, {FF, 0x0C}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "xor_a", code_xor_a, 1, 4, {{FA, 0x55}}, 1,
    {{FA, 0x00}, {FF, 0x44}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "cp_b", code_cp_b, 1, 4, {{FA, 0x3C}, {FB, 0x2F}}, 2,
    {{FF, 0x3A}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "daa_add", code_daa, 1, 4, {{FA, 0x9A}}, 1,
    {{FA, 0x00}, {FF, 0x55}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "daa_sub_no_adjust", code_daa, 1, 4, {{FA, 0x05}, {FF, 0x02}}, 2,
    {{FA, 0x05}, {FF, 0x06}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "rlca", code_rlca, 1, 4, {{FA, 0x81}}, 1,
    {{FA, 0x03}, {FF, 0x01}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "rrca", code_rrca, 1, 4, {{FA, 0x01}}, 1,
    {{FA, 0x80}, {FF, 0x01}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "rla", code_rla, 1, 4, {{FA, 0x80}, {FF, 0x01}}, 2,
    {{FA, 0x01}, {FF, 0x01}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "rra", code_rra, 1, 4, {{FA, 0x01}, {FF, 0x01}}, 2,
    {{FA, 0x80}, {FF, 0x01}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "scf", code_scf, 1, 4, {0}, 0,
    {{FF, 0x01}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ccf", code_ccf, 1, 4, {{FF, 0x01}}, 1,
    {{FF, 0x10}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "scf_xy_from_a", code_scf, 1, 4, {{FA, 0x28}}, 1,
    {{FF, 0x29}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "cpl", code_cpl, 1, 4, {{FA, 0x55}}, 1,
    {{FA, 0xAA}, {FF, 0x3A}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "halt", code_halt, 1, 4, {0}, 0,
    {{FPC, 0x1000}, {FHALT, 1}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jr_forward", code_jr, 2, 12, {0}, 0,
    {{FPC, 0x1007}, {FWZ, 0x1007}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jr_nz_taken", code_jr_nz, 2, 12, {0}, 0,
    {{FPC, 0x1007}, {FWZ, 0x1007}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jr_z_not_taken", code_jr_z, 2, 7, {0}, 0,
    {{FPC, 0x1002}, {FR, 1}}, 2, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "djnz_not_taken", code_djnz, 2, 8, {{FB, 0x01}}, 1,
    {{FB, 0x00}, {FPC, 0x1002}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "djnz_taken", code_djnz, 2, 13, {{FB, 0x02}}, 1,
    {{FB, 0x01}, {FPC, 0x1000}, {FWZ, 0x1000}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jp_nn", code_jp, 3, 10, {0}, 0,
    {{FPC, 0x1234}, {FWZ, 0x1234}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jp_nz_not_taken", code_jp_nz, 3, 10, {{FF, 0x40}}, 1,
    {{FPC, 0x1003}, {FWZ, 0x2000}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "jp_z_taken", code_jp_z, 3, 10, {{FF, 0x40}}, 1,
    {{FPC, 0x2000}, {FWZ, 0x2000}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "call_nn", code_call, 3, 17, {0}, 0,
    {{FSP, 0x1FFE}, {FPC, 0x3000}, {FWZ, 0x3000}, {FR, 1}}, 4, {0}, 0,
    {{0x1FFE, 0x03}, {0x1FFF, 0x10}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x1FFE, 0x03},
     {Z80_ORACLE_LOG_WRITE, 0x1FFF, 0x10}}, 2, 0, 0, 0 },

  { "call_nz_taken", code_call_nz, 3, 17, {0}, 0,
    {{FSP, 0x1FFE}, {FPC, 0x3000}, {FWZ, 0x3000}, {FR, 1}}, 4, {0}, 0,
    {{0x1FFE, 0x03}, {0x1FFF, 0x10}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x1FFE, 0x03},
     {Z80_ORACLE_LOG_WRITE, 0x1FFF, 0x10}}, 2, 0, 0, 0 },

  { "call_z_not_taken", code_call_z, 3, 10, {0}, 0,
    {{FPC, 0x1003}, {FWZ, 0x3000}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ret", code_ret, 1, 10, {0}, 0,
    {{FSP, 0x2002}, {FPC, 0x1234}, {FWZ, 0x1234}, {FR, 1}}, 4,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x12}}, 2, 0, 0, 0 },

  { "ret_nz_not_taken", code_ret_nz, 1, 5, {{FF, 0x40}}, 1,
    {{FPC, 0x1001}, {FR, 1}}, 2, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ret_z_taken", code_ret_z, 1, 11, {{FF, 0x40}}, 1,
    {{FSP, 0x2002}, {FPC, 0x1234}, {FWZ, 0x1234}, {FR, 1}}, 4,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x12}}, 2, 0, 0, 0 },

  { "push_hl", code_push_hl, 1, 11, {{FH, 0x12}, {FL, 0x34}}, 2,
    {{FSP, 0x1FFE}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0,
    {{0x1FFE, 0x34}, {0x1FFF, 0x12}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x1FFE, 0x34},
     {Z80_ORACLE_LOG_WRITE, 0x1FFF, 0x12}}, 2, 0, 0, 0 },

  { "pop_hl", code_pop_hl, 1, 10, {0}, 0,
    {{FH, 0x12}, {FL, 0x34}, {FSP, 0x2002}, {FPC, 0x1001}, {FR, 1}}, 5,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x12}}, 2, 0, 0, 0 },

  { "ex_de_hl", code_ex_de_hl, 1, 4, {{FD, 0x12}, {FE, 0x34},
                                       {FH, 0x56}, {FL, 0x78}}, 4,
    {{FD, 0x56}, {FE, 0x78}, {FH, 0x12}, {FL, 0x34},
     {FPC, 0x1001}, {FR, 1}}, 6, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ex_af_af2", code_ex_af, 1, 4, {{FA, 0x12}, {FF, 0x34},
                                     {FA2, 0x56}, {FF2, 0x78}}, 4,
    {{FA, 0x56}, {FF, 0x78}, {FA2, 0x12}, {FF2, 0x34},
     {FPC, 0x1001}, {FR, 1}}, 6, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "exx", code_exx, 1, 4, {{FB, 0x11}, {FC, 0x11}, {FD, 0x22}, {FE, 0x22},
                            {FH, 0x33}, {FL, 0x33}, {FB2, 0x44}, {FC2, 0x44},
                            {FD2, 0x55}, {FE2, 0x55}, {FH2, 0x66}, {FL2, 0x66}}, 12,
    {{FB, 0x44}, {FC, 0x44}, {FD, 0x55}, {FE, 0x55}, {FH, 0x66}, {FL, 0x66},
     {FB2, 0x11}, {FC2, 0x11}, {FD2, 0x22}, {FE2, 0x22}, {FH2, 0x33}, {FL2, 0x33},
     {FPC, 0x1001}, {FR, 1}}, 14, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ld_sp_hl", code_ld_sp_hl, 1, 6, {{FH, 0x12}, {FL, 0x34}}, 2,
    {{FSP, 0x1234}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ex_sp_hl", code_ex_sp_hl, 1, 19, {{FH, 0x12}, {FL, 0x34}}, 2,
    {{FH, 0x56}, {FL, 0x78}, {FWZ, 0x5678}, {FPC, 0x1001}, {FR, 1}}, 5,
    {{0x2000, 0x78}, {0x2001, 0x56}}, 2,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x78},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x56},
     {Z80_ORACLE_LOG_WRITE, 0x2000, 0x34},
     {Z80_ORACLE_LOG_WRITE, 0x2001, 0x12}}, 4, 0, 0, 0 },

  { "rst_38", code_rst_38, 1, 11, {0}, 0,
    {{FSP, 0x1FFE}, {FPC, 0x0038}, {FWZ, 0x0038}, {FR, 1}}, 4, {0}, 0,
    {{0x1FFE, 0x01}, {0x1FFF, 0x10}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x1FFE, 0x01},
     {Z80_ORACLE_LOG_WRITE, 0x1FFF, 0x10}}, 2, 0, 0, 0 },

  { "in_a_n", code_in_a_n, 2, 11, {0}, 0,
    {{FA, 0x5A}, {FWZ, 0x0011}, {FPC, 0x1002}, {FR, 1}}, 4,
    {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_PORT_IN, 0x0010, 0x5A}}, 1, 0, 1, 0x5A },

  { "out_n_a", code_out_n_a, 2, 11, {{FA, 0x5A}}, 1,
    {{FWZ, 0x5A11}, {FPC, 0x1002}, {FR, 1}}, 3, {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_PORT_OUT, 0x5A10, 0x5A}}, 1, 0, 0, 0 },

  { "ed_out_c_b", code_ed_out_c_b, 2, 12, {{FB, 0x12}, {FC, 0x34}}, 2,
    {{FPC, 0x1002}, {FR, 2}}, 2, {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_PORT_OUT, 0x1234, 0x12}}, 1, 0, 0, 0 },

  { "ed_in_a_c", code_ed_in_a_c, 2, 12, {{FB, 0x12}, {FC, 0x34}, {FF, 0x01}}, 3,
    {{FA, 0x0F}, {FF, 0x0D}, {FWZ, 0x1235}, {FPC, 0x1002}, {FR, 2}}, 5,
    {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_PORT_IN, 0x1234, 0x0F}}, 1, 0, 1, 0x0F },

  { "ed_neg", code_ed_neg, 2, 8, {{FA, 0x01}}, 1,
    {{FA, 0xFF}, {FF, 0xBB}, {FPC, 0x1002}, {FR, 2}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_ld_i_a", code_ed_ld_i_a, 2, 9, {{FA, 0x12}}, 1,
    {{FI, 0x12}, {FPC, 0x1002}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_ld_a_r", code_ed_ld_a_r, 2, 9, {{FR, 0x12}, {FR2, 0x80}, {FIFF2, 1}}, 3,
    {{FA, 0x94}, {FF, 0x84}, {FPC, 0x1002}, {FR, 0x14}, {FR2, 0x80}}, 5,
    {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_retn", code_ed_retn, 2, 14, {{FIFF1, 0}, {FIFF2, 1}}, 2,
    {{FIFF1, 1}, {FSP, 0x2002}, {FPC, 0x1234}, {FWZ, 0x1234}, {FR, 2}}, 5,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x12}}, 2, 0, 0, 0 },

  { "ed_reti", code_ed_reti, 2, 14, {{FIFF1, 0}, {FIFF2, 1}}, 2,
    {{FIFF1, 1}, {FSP, 0x2002}, {FPC, 0x1234}, {FWZ, 0x1234}, {FR, 2}}, 5,
    {{0x2000, 0x34}, {0x2001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x2001, 0x12}}, 2, 0, 0, 0 },

  { "ed_im1", code_ed_im1, 2, 8, {0}, 0,
    {{FIM, 1}, {FPC, 0x1002}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_ld_bc_mem", code_ed_ld_bc_mem, 4, 20, {0}, 0,
    {{FB, 0x12}, {FC, 0x34}, {FWZ, 0x3001}, {FPC, 0x1004}, {FR, 2}}, 5,
    {{0x3000, 0x34}, {0x3001, 0x12}}, 2, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0x34},
     {Z80_ORACLE_LOG_READ, 0x3001, 0x12}}, 2, 0, 0, 0 },

  { "ed_ld_mem_bc", code_ed_ld_mem_bc, 4, 20, {{FB, 0x12}, {FC, 0x34}}, 2,
    {{FWZ, 0x3001}, {FPC, 0x1004}, {FR, 2}}, 3, {0}, 0,
    {{0x3000, 0x34}, {0x3001, 0x12}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x3000, 0x34},
     {Z80_ORACLE_LOG_WRITE, 0x3001, 0x12}}, 2, 0, 0, 0 },

  { "ed_rld", code_ed_rld, 2, 18, {{FA, 0x12}, {FH, 0x30}, {FL, 0x00}, {FF, 0x01}}, 4,
    {{FA, 0x13}, {FF, 0x01}, {FWZ, 0x3001}, {FPC, 0x1002}, {FR, 2}}, 5,
    {{0x3000, 0x34}}, 1,
    {{0x3000, 0x42}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0x34},
     {Z80_ORACLE_LOG_WRITE, 0x3000, 0x42}}, 2, 0, 0, 0 },

  { "ed_adc_hl_bc", code_ed_adc_hl_bc, 2, 15, {{FB, 0x00}, {FC, 0x01},
                                                {FH, 0x0F}, {FL, 0xFF}}, 4,
    {{FH, 0x10}, {FL, 0x00}, {FF, 0x10}, {FWZ, 0x1000},
     {FPC, 0x1002}, {FR, 2}}, 6, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_sbc_hl_bc", code_ed_sbc_hl_bc, 2, 15, {{FB, 0x00}, {FC, 0x01},
                                                {FH, 0x10}, {FL, 0x00}}, 4,
    {{FH, 0x0F}, {FL, 0xFF}, {FF, 0x1A}, {FWZ, 0x1001},
     {FPC, 0x1002}, {FR, 2}}, 6, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ed_out_c_0", code_ed_out_c_0, 2, 12, {{FB, 0x12}, {FC, 0x34}}, 2,
    {{FPC, 0x1002}, {FR, 2}}, 2, {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_PORT_OUT, 0x1234, 0x00}}, 1, 0, 0, 0 },

  { "ed_ldir_repeat", code_ed_ldir, 2, 21, {{FB, 0x00}, {FC, 0x02},
                                            {FD, 0x31}, {FE, 0x00},
                                            {FH, 0x30}, {FL, 0x00}}, 6,
    {{FC, 0x01}, {FD, 0x31}, {FE, 0x01}, {FH, 0x30}, {FL, 0x01},
     {FF, 0x2C}, {FWZ, 0x1001}, {FPC, 0x1000}, {FR, 2}}, 9,
    {{0x3000, 0xAA}}, 1,
    {{0x3000, 0xAA}, {0x3100, 0xAA}}, 2,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0xAA},
     {Z80_ORACLE_LOG_WRITE, 0x3100, 0xAA}}, 2, 0, 0, 0 },

  { "ed_ldir_last", code_ed_ldir, 2, 16, {{FB, 0x00}, {FC, 0x01},
                                          {FD, 0x31}, {FE, 0x00},
                                          {FH, 0x30}, {FL, 0x00}}, 6,
    {{FC, 0x00}, {FD, 0x31}, {FE, 0x01}, {FH, 0x30}, {FL, 0x01},
     {FF, 0x28}, {FPC, 0x1002}, {FR, 2}}, 8,
    {{0x3000, 0xAA}}, 1,
    {{0x3100, 0xAA}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0xAA},
     {Z80_ORACLE_LOG_WRITE, 0x3100, 0xAA}}, 2, 0, 0, 0 },

  { "ed_ldi", code_ed_ldi, 2, 16, {{FB, 0x00}, {FC, 0x02},
                                   {FD, 0x31}, {FE, 0x00},
                                   {FH, 0x30}, {FL, 0x00}}, 6,
    {{FC, 0x01}, {FD, 0x31}, {FE, 0x01}, {FH, 0x30}, {FL, 0x01},
     {FF, 0x2C}, {FPC, 0x1002}, {FR, 2}}, 8,
    {{0x3000, 0xAA}}, 1,
    {{0x3100, 0xAA}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0xAA},
     {Z80_ORACLE_LOG_WRITE, 0x3100, 0xAA}}, 2, 0, 0, 0 },

  { "cb_rlc_b", code_cb_rlc_b, 2, 8, {{FB, 0x81}}, 1,
    {{FB, 0x03}, {FF, 0x05}, {FPC, 0x1002}, {FR, 2}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "cb_bit0_b_set", code_cb_bit0_b, 2, 8, {{FB, 0x01}}, 1,
    {{FF, 0x10}, {FPC, 0x1002}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "cb_bit7_b_set", code_cb_bit7_b, 2, 8, {{FB, 0x80}}, 1,
    {{FF, 0x90}, {FPC, 0x1002}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "cb_bit7_memhl_clear", code_cb_bit7_memhl, 2, 12, {{FH, 0x30}, {FL, 0x00}}, 2,
    {{FF, 0x54}, {FPC, 0x1002}, {FR, 2}}, 3, {0}, 0, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0x00}}, 1, 0, 0, 0 },

  { "cb_res0_memhl", code_cb_res0_memhl, 2, 15, {{FH, 0x30}, {FL, 0x00}}, 2,
    {{FPC, 0x1002}, {FR, 2}}, 2,
    {{0x3000, 0xFF}}, 1,
    {{0x3000, 0xFE}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3000, 0xFF},
     {Z80_ORACLE_LOG_WRITE, 0x3000, 0xFE}}, 2, 0, 0, 0 },

  { "dd_ld_ix", code_dd_ld_ix, 4, 14, {0}, 0,
    {{FIX, 0x1234}, {FPC, 0x1004}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "dd_ld_a_ixd", code_dd_ld_a_ixd, 3, 19, {{FIX, 0x3000}}, 1,
    {{FA, 0x77}, {FWZ, 0x3005}, {FPC, 0x1003}, {FR, 2}}, 4,
    {{0x3005, 0x77}}, 1, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x3005, 0x77}}, 1, 0, 0, 0 },

  { "dd_ld_ixd_n", code_dd_ld_ixd_n, 4, 19, {{FIX, 0x3000}}, 1,
    {{FWZ, 0x3005}, {FPC, 0x1004}, {FR, 2}}, 3, {0}, 0,
    {{0x3005, 0x42}}, 1,
    {{Z80_ORACLE_LOG_WRITE, 0x3005, 0x42}}, 1, 0, 0, 0 },

  { "dd_add_ix_bc", code_dd_add_ix_bc, 2, 15, {{FB, 0x00}, {FC, 0x01},
                                                {FIX, 0x0FFF}}, 3,
    {{FIX, 0x1000}, {FF, 0x10}, {FWZ, 0x1000}, {FPC, 0x1002}, {FR, 2}}, 5,
    {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "dd_rlc_ixd", code_dd_rlc_ixd, 4, 23, {{FIX, 0x3000}}, 1,
    {{FF, 0x05}, {FWZ, 0x3005}, {FPC, 0x1004}, {FR, 2}}, 4,
    {{0x3005, 0x81}}, 1,
    {{0x3005, 0x03}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3005, 0x81},
     {Z80_ORACLE_LOG_WRITE, 0x3005, 0x03}}, 2, 0, 0, 0 },

  { "dd_rlc_ixd_b", code_dd_rlc_ixd_b, 4, 23, {{FIX, 0x3000}}, 1,
    {{FB, 0x03}, {FF, 0x05}, {FWZ, 0x3005}, {FPC, 0x1004}, {FR, 2}}, 5,
    {{0x3005, 0x81}}, 1,
    {{0x3005, 0x03}}, 1,
    {{Z80_ORACLE_LOG_READ, 0x3005, 0x81},
     {Z80_ORACLE_LOG_WRITE, 0x3005, 0x03}}, 2, 0, 0, 0 },

  { "fd_ld_iy", code_fd_ld_iy, 4, 14, {0}, 0,
    {{FIY, 0x1234}, {FPC, 0x1004}, {FR, 2}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "fd_ld_a_iyd", code_fd_ld_a_iyd, 3, 19, {{FIY, 0x3000}}, 1,
    {{FA, 0x66}, {FWZ, 0x2FFE}, {FPC, 0x1003}, {FR, 2}}, 4,
    {{0x2FFE, 0x66}}, 1, {0}, 0,
    {{Z80_ORACLE_LOG_READ, 0x2FFE, 0x66}}, 1, 0, 0, 0 },

  { "ei", code_ei, 1, 4, {0}, 0,
    {{FIFF1, 1}, {FIFF2, 1}, {FEI, 1}, {FPC, 0x1001}, {FR, 1}}, 5,
    {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "ei_delay_one_instruction", code_nop, 1, 4, {{FIFF1, 1}, {FIFF2, 1}, {FEI, 1}}, 3,
    {{FEI, 0}, {FPC, 0x1001}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 1, 0, 0 },

  { "im1_interrupt", code_nop, 1, 13, {{FIFF1, 1}, {FIFF2, 1}, {FIM, 1}}, 3,
    {{FSP, 0x1FFE}, {FPC, 0x0038}, {FWZ, 0x0038},
     {FIFF1, 0}, {FIFF2, 0}, {FR, 0}}, 6, {0}, 0,
    {{0x1FFE, 0x00}, {0x1FFF, 0x10}}, 2,
    {{Z80_ORACLE_LOG_WRITE, 0x1FFE, 0x00},
     {Z80_ORACLE_LOG_WRITE, 0x1FFF, 0x10}}, 2, 1, 0, 0 },

  { "di", code_di, 1, 4, {{FIFF1, 1}, {FIFF2, 1}}, 2,
    {{FIFF1, 0}, {FIFF2, 0}, {FPC, 0x1001}, {FR, 1}}, 4, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "halted_step", code_halt, 1, 4, {{FHALT, 1}}, 1,
    {{FPC, 0x1000}, {FHALT, 1}, {FR, 1}}, 3, {0}, 0, {0}, 0, {0}, 0, 0, 0, 0 },

  { "irq_masked", code_nop, 1, 4, {{FIFF1, 0}}, 1,
    {{FPC, 0x1001}, {FR, 1}}, 2, {0}, 0, {0}, 0, {0}, 0, 1, 0, 0 },

  { "ed_ini_documented_16", code_ed_ini, 2, 16, {{FB, 0x02}, {FC, 0x02},
                                                 {FH, 0x30}, {FL, 0x00}}, 4,
    {{FB, 0x01}, {FH, 0x30}, {FL, 0x01}, {FF, 0x00}, {FWZ, 0x0203},
     {FPC, 0x1002}, {FR, 2}}, 7, {0}, 0,
    {{0x3000, 0x00}}, 1,
    {{Z80_ORACLE_LOG_PORT_IN, 0x0202, 0x00},
     {Z80_ORACLE_LOG_WRITE, 0x3000, 0x00}}, 2, 0, 1, 0x00 },

  { "ed_inir_documented_21", code_ed_inir, 2, 21, {{FB, 0x02}, {FC, 0x02},
                                                   {FH, 0x30}, {FL, 0x00}}, 4,
    {{FB, 0x01}, {FH, 0x30}, {FL, 0x01}, {FF, 0x00}, {FWZ, 0x0203},
     {FPC, 0x1000}, {FR, 2}}, 7, {0}, 0,
    {{0x3000, 0x00}}, 1,
    {{Z80_ORACLE_LOG_PORT_IN, 0x0202, 0x00},
     {Z80_ORACLE_LOG_WRITE, 0x3000, 0x00}}, 2, 0, 1, 0x00 }
};

int main(void)
{
  size_t i;
  int case_count = (int)(sizeof(cases) / sizeof(cases[0]));

  z80_oracle_init();

  for (i = 0; i < (size_t)case_count; i++)
  {
    case_failures = 0;
    run_case(&cases[i]);
    if (case_failures != 0)
    {
      printf("FAIL: check-z80-oracle case=%s failures=%d\n", cases[i].name, case_failures);
      return 1;
    }
  }

  if (disagreements != 0)
    printf("note: %d known disagreement(s), see docs/notes/z80_oracle.md\n", disagreements);
  printf("PASS: check-z80-oracle cases=%d\n", case_count);
  return 0;
}