#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "difftest.h"
#include MUSASHI_HEADER
#include "timing.h"

extern unsigned char m68ki_cycles[][0x10000];

#define CPU_CYCLE_CLOCKS 7
#define MEM_MASK 0xFFFFFFu
#define MEM_SIZE 0x1000000u
#define OPCODE_ADDR 0x1000u
#define VECTOR_BASE 0x00E000u
#define VECTOR_END 0x00E400u
#define WRITE_LOG_CAP 65536
#define BYTE_LIST_CAP 65536
#define ACCESS_LOG_CAP 65536
#define ACCESS_REPORT_MAX 12
#define FAMILY_CAP 256
#define MAX_CASE_LEN 10

enum {
  ACCESS_OFF = 0,
  ACCESS_ORACLE = 1,
  ACCESS_NATIVE = 2
};

struct write_rec {
  uint32_t addr;
  uint8_t before;
  uint8_t after;
};

struct access_rec {
  uint32_t addr;
  uint32_t value;
  uint8_t size;
  uint8_t write;
};

struct byte_rec {
  uint32_t addr;
  uint8_t value;
};

struct start_state {
  uint32_t d[8];
  uint32_t a[8];
  uint32_t usp;
  uint16_t ccr;
  uint8_t imask;
};

struct run_result {
  uint32_t d[8];
  uint32_t a[8];
  uint32_t usp;
  uint32_t pc;
  uint16_t sr;
};

struct family_stat {
  const char *name;
  int cases;
  int failed;
  int skipped;
};

static uint8_t mem[MEM_SIZE];
static struct write_rec write_log[WRITE_LOG_CAP];
static int write_log_len;
static struct access_rec oracle_access[ACCESS_LOG_CAP];
static struct access_rec native_access[ACCESS_LOG_CAP];
static int oracle_access_len;
static int native_access_len;
static int access_target;
static struct byte_rec want_bytes[BYTE_LIST_CAP];
static struct byte_rec got_bytes[BYTE_LIST_CAP];
static struct family_stat families[FAMILY_CAP];
static int family_count;

static uint32_t rng_state;
static uint32_t seed_in_use;
static int trap_armed;
static char trap_reason[128];
static jmp_buf trap_jmp;
static struct cpu test_cpu;
static int test_trapped;

struct cpu g_cpu;

static int max_report = 20;
static int reported_states;
static int check_cycles;
static int check_access;
static int odd_addresses;
static int vary_imask;

static uint32_t rnd32(void)
{
  uint32_t x = rng_state;
  x ^= x << 13;
  x ^= x >> 17;
  x ^= x << 5;
  rng_state = x;
  return x;
}

static void mem_write8(uint32_t addr, uint8_t value)
{
  addr &= MEM_MASK;
  if (write_log_len == WRITE_LOG_CAP) {
    fprintf(stderr, "difftest: write log overflow\n");
    exit(2);
  }
  write_log[write_log_len].addr = addr;
  write_log[write_log_len].before = mem[addr];
  write_log[write_log_len].after = value;
  write_log_len++;
  mem[addr] = value;
}

static void mem_write16(uint32_t addr, uint16_t value)
{
  mem_write8(addr, (uint8_t)(value >> 8));
  mem_write8(addr + 1, (uint8_t)value);
}

static uint8_t mem_load8(uint32_t addr)
{
  return mem[addr & MEM_MASK];
}

static uint16_t mem_load16(uint32_t addr)
{
  addr &= MEM_MASK;
  return (uint16_t)((mem[addr] << 8) | mem[(addr + 1) & MEM_MASK]);
}

static uint32_t mem_load32(uint32_t addr)
{
  uint32_t hi = mem_load16(addr);
  uint32_t lo = mem_load16(addr + 2);
  return (hi << 16) | lo;
}

static void log_access(uint32_t addr, int size, int write, uint32_t value)
{
  struct access_rec *log;
  int *len;

  if (access_target == ACCESS_ORACLE) {
    log = oracle_access;
    len = &oracle_access_len;
  } else if (access_target == ACCESS_NATIVE) {
    log = native_access;
    len = &native_access_len;
  } else {
    return;
  }
  if (*len == ACCESS_LOG_CAP) {
    fprintf(stderr, "difftest: access log overflow\n");
    exit(2);
  }
  log[*len].addr = addr & MEM_MASK;
  log[*len].value = value;
  log[*len].size = (uint8_t)size;
  log[*len].write = (uint8_t)write;
  (*len)++;
}

uint8_t rd8(uint32_t addr)
{
  uint8_t value = mem_load8(addr);
  log_access(addr, 1, 0, value);
  return value;
}

uint16_t rd16(uint32_t addr)
{
  uint16_t value = mem_load16(addr);
  log_access(addr, 2, 0, value);
  return value;
}

uint32_t rd32(uint32_t addr)
{
  uint32_t hi = rd16(addr);
  uint32_t lo = rd16(addr + 2);
  return (hi << 16) | lo;
}

void wr8(uint32_t addr, uint8_t value)
{
  mem_write8(addr, value);
  log_access(addr, 1, 1, value);
}

void wr16(uint32_t addr, uint16_t value)
{
  mem_write16(addr, value);
  log_access(addr, 2, 1, value);
}

void wr32(uint32_t addr, uint32_t value)
{
  wr16(addr, (uint16_t)(value >> 16));
  wr16(addr + 2, (uint16_t)value);
}

unsigned int m68k_read_memory_8(unsigned int address)
{
  return rd8(address);
}

unsigned int m68k_read_memory_16(unsigned int address)
{
  return rd16(address);
}

unsigned int m68k_read_memory_32(unsigned int address)
{
  return rd32(address);
}

unsigned int m68k_read_immediate_16(unsigned int address)
{
  return mem_load16(address);
}

unsigned int m68k_read_immediate_32(unsigned int address)
{
  return mem_load32(address);
}

unsigned int m68k_read_pcrelative_8(unsigned int address)
{
  return rd8(address);
}

unsigned int m68k_read_pcrelative_16(unsigned int address)
{
  return rd16(address);
}

unsigned int m68k_read_pcrelative_32(unsigned int address)
{
  return rd32(address);
}

unsigned int m68k_read_disassembler_8(unsigned int address)
{
  return mem_load8(address);
}

unsigned int m68k_read_disassembler_16(unsigned int address)
{
  return mem_load16(address);
}

unsigned int m68k_read_disassembler_32(unsigned int address)
{
  return mem_load32(address);
}

void m68k_write_memory_8(unsigned int address, unsigned int value)
{
  wr8(address, (uint8_t)value);
}

void m68k_write_memory_16(unsigned int address, unsigned int value)
{
  wr16(address, (uint16_t)value);
}

void m68k_write_memory_32(unsigned int address, unsigned int value)
{
  wr32(address, value);
}

void m68k_write_memory_32_pd(unsigned int address, unsigned int value)
{
  /* A predecrement long store reaches the bus low word first, at the higher address. */
  wr16(address + 2, (uint16_t)value);
  wr16(address, (uint16_t)(value >> 16));
}

_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  (void)pc;
  snprintf(trap_reason, sizeof trap_reason, "%s", reason);
  if (!trap_armed) {
    fprintf(stderr, "difftest: trap outside a case: %s\n", reason);
    exit(2);
  }
  longjmp(trap_jmp, 1);
}

void m68k_trap_unknown(struct cpu *c)
{
  m68k_trap(c, c->pc, "unknown function target");
}

void m68k_jump(struct cpu *c)
{
  m68k_trap(c, c->pc, "indirect jump");
}

int m68k_irq(struct cpu *c, uint32_t ret_pc)
{
  m68k_trap(c, ret_pc, "interrupt");
}

int m68k_sync(struct cpu *c, uint32_t pc)
{
  (void)c;
  (void)pc;
  return 0;
}

void m68k_trace(struct cpu *c, uint32_t pc)
{
  (void)c;
  (void)pc;
}

void m68k_set_sr(struct cpu *c, uint16_t sr)
{
  c->s = (uint8_t)((sr >> 13) & 1);
  c->imask = (uint8_t)((sr >> 8) & 7);
  m68k_set_ccr(c, sr);
  if (!(sr & 0x2000)) m68k_trap(c, 0, "left supervisor mode");
}

static void undo_writes(void)
{
  while (write_log_len > 0) {
    write_log_len--;
    mem[write_log[write_log_len].addr] = write_log[write_log_len].before;
  }
}

static int collect_bytes(struct byte_rec *out)
{
  int n = 0;
  for (int i = write_log_len - 1; i >= 0; i--) {
    uint32_t addr = write_log[i].addr;
    int seen = 0;
    for (int j = 0; j < n; j++) {
      if (out[j].addr == addr) {
        seen = 1;
        break;
      }
    }
    if (seen) continue;
    out[n].addr = addr;
    out[n].value = write_log[i].after;
    n++;
  }
  for (int i = 1; i < n; i++) {
    struct byte_rec rec = out[i];
    int j = i - 1;
    while (j >= 0 && out[j].addr > rec.addr) {
      out[j + 1] = out[j];
      j--;
    }
    out[j + 1] = rec;
  }
  return n;
}

static uint32_t edge_value(void)
{
  static const uint32_t fixed[9] = {
    0x00000000u, 0x00000001u, 0xFFFFFFFFu, 0x80000000u, 0x7FFFFFFFu,
    0x0000FFFFu, 0x00008000u, 0x000000FFu, 0x00000080u
  };
  uint32_t pick = rnd32() % 10u;
  if (pick < 9u) return fixed[pick];
  return rnd32() % 64u;
}

static uint32_t random_data(void)
{
  if ((rnd32() & 3u) == 0) return edge_value();
  return rnd32();
}

static uint32_t random_address(void)
{
  return rnd32() & 0xFFFFFFFEu;
}

static int opcode_is_byte_size(uint16_t op)
{
  switch (op >> 12) {
  case 0x0:
    if ((op & 0x0138) == 0x0108) return 0;
    if (((op >> 8) & 0xF) == 1) return 1;
    if (((op >> 8) & 0xF) == 8) return 1;
    return (op & 0xC0) == 0;
  case 0x1:
    return 1;
  case 0x4:
    if ((op & 0xFFC0) == 0x4AC0) return 1;
    return (op & 0xC0) == 0;
  case 0x5:
  case 0x8:
  case 0x9:
  case 0xB:
  case 0xC:
  case 0xD:
  case 0xE:
    return (op & 0xC0) == 0;
  default:
    return 0;
  }
}

static void make_state(int index, int byte_case, struct start_state *st)
{
  st->imask = 7;
  if (index == 0) {
    for (int i = 0; i < 8; i++) {
      st->d[i] = 0;
      st->a[i] = 0;
    }
    st->ccr = 0;
  } else if (index == 1) {
    for (int i = 0; i < 8; i++) {
      st->d[i] = 0xFFFFFFFFu;
      st->a[i] = random_address();
    }
    st->ccr = 0x1F;
  } else {
    for (int i = 0; i < 8; i++) {
      st->d[i] = random_data();
      st->a[i] = random_address();
    }
    st->ccr = (uint16_t)(rnd32() & 0x1Fu);
  }
  if (odd_addresses && byte_case) {
    for (int i = 0; i < 7; i++) st->a[i] |= (uint32_t)(index & 1);
  }
  st->usp = random_data();
  if (vary_imask) st->imask = (uint8_t)(rnd32() % 8u);
}

/* An exception is only real when the core stacked the 68000 status/return frame.
 * A control-transfer instruction can reach any address, including one inside the
 * fake vector area, without taking an exception. The frame is located through the
 * resulting A7 instead of an assumed 6-byte decrement, because a faulting
 * instruction may already have adjusted A7 while evaluating its operand. The
 * stacked status word is the core's final SR: the faulting instruction may have
 * set flags before it raised the exception, so the start CCR cannot be used. */
static int reference_exception_vector(const struct run_result *want, int insn_len)
{
  uint32_t pc = want->pc & MEM_MASK;
  uint32_t sp = want->a[7] & MEM_MASK;
  uint32_t pushed_pc;

  if (pc < VECTOR_BASE || pc >= VECTOR_END) return -1;
  if ((pc & 3u) != 0) return -1;
  if (mem_load16(sp) != want->sr) return -1;
  pushed_pc = mem_load32(sp + 2);
  if (pushed_pc != OPCODE_ADDR && pushed_pc != OPCODE_ADDR + (uint32_t)insn_len) return -1;
  return (int)((pc - VECTOR_BASE) / 4u);
}

static void run_musashi(const struct start_state *st, struct run_result *out, int *used_cycles)
{
  oracle_access_len = 0;
  m68k_pulse_reset();
  /* After a reset Musashi's first m68k_execute() only consumes the reset's cycle debt and runs nothing. */
  m68k_execute(1);
  for (int i = 0; i < 8; i++) m68k_set_reg((m68k_register_t)(M68K_REG_D0 + i), st->d[i]);
  for (int i = 0; i < 7; i++) m68k_set_reg((m68k_register_t)(M68K_REG_A0 + i), st->a[i]);
  m68k_set_reg(M68K_REG_SR, (unsigned int)(0x2000u | ((unsigned int)st->imask << 8) | st->ccr));
  m68k_set_reg(M68K_REG_A7, st->a[7]);
  /* In supervisor mode Musashi keeps the user stack pointer apart from A7, so this must follow the SR write. */
  m68k_set_reg(M68K_REG_USP, st->usp);
  m68k_set_reg(M68K_REG_PC, OPCODE_ADDR);

  access_target = check_access ? ACCESS_ORACLE : ACCESS_OFF;
  *used_cycles = m68k_execute(1);
  access_target = ACCESS_OFF;

  for (int i = 0; i < 8; i++) out->d[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_D0 + i));
  for (int i = 0; i < 8; i++) out->a[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_A0 + i));
  out->usp = m68k_get_reg(NULL, M68K_REG_USP);
  out->pc = m68k_get_reg(NULL, M68K_REG_PC);
  out->sr = (uint16_t)m68k_get_reg(NULL, M68K_REG_SR);
}

static void run_test(const struct difftest_case *tc, const struct start_state *st, struct run_result *out,
                     int64_t *charged_clocks)
{
  memset(&test_cpu, 0, sizeof test_cpu);
  for (int i = 0; i < 8; i++) {
    test_cpu.d[i] = st->d[i];
    test_cpu.a[i] = st->a[i];
  }
  test_cpu.pc = OPCODE_ADDR;
  test_cpu.usp = st->usp;
  m68k_set_ccr(&test_cpu, st->ccr);
  test_cpu.imask = st->imask;
  test_cpu.s = 1;
  test_cpu.irq = 0;
  test_cpu.cycles = 0;
  test_cpu.pending = 0;
  test_cpu.cycle_end = (int64_t)1 << 62;
  g_cpu = test_cpu;

  native_access_len = 0;
  trap_reason[0] = '\0';
  test_trapped = 0;
  trap_armed = 1;
  access_target = check_access ? ACCESS_NATIVE : ACCESS_OFF;
  if (setjmp(trap_jmp) == 0) {
    tc->fn(&test_cpu);
  } else {
    test_trapped = 1;
  }
  access_target = ACCESS_OFF;
  trap_armed = 0;
  g_cpu = test_cpu;

  *charged_clocks = test_cpu.cycles + test_cpu.pending;

  for (int i = 0; i < 8; i++) {
    out->d[i] = test_cpu.d[i];
    out->a[i] = test_cpu.a[i];
  }
  out->usp = test_cpu.usp;
  out->pc = test_cpu.pc;
  out->sr = m68k_get_sr(&test_cpu);
}

static int compare_registers(FILE *out, const struct run_result *want, const struct run_result *got,
                             int want_exception, int got_trapped)
{
  int diffs = 0;

  if (want_exception >= 0) {
    if (!got_trapped) {
      if (out) fprintf(out, "  outcome: expected exception vector %d got no trap\n", want_exception);
      return 1;
    }
    return 0;
  }
  if (got_trapped) {
    if (out) fprintf(out, "  outcome: expected no trap got trap: %s\n", trap_reason);
    return 1;
  }

  for (int i = 0; i < 8; i++) {
    if (want->d[i] != got->d[i]) {
      if (out) fprintf(out, "  d%d: expected %08X got %08X\n", i, want->d[i], got->d[i]);
      diffs++;
    }
  }
  for (int i = 0; i < 8; i++) {
    if (want->a[i] != got->a[i]) {
      if (out) fprintf(out, "  a%d: expected %08X got %08X\n", i, want->a[i], got->a[i]);
      diffs++;
    }
  }
  if (want->usp != got->usp) {
    if (out) fprintf(out, "  usp: expected %08X got %08X\n", want->usp, got->usp);
    diffs++;
  }
  if ((want->pc & MEM_MASK) != (got->pc & MEM_MASK)) {
    if (out) fprintf(out, "  pc: expected %06X got %06X\n", want->pc & MEM_MASK, got->pc & MEM_MASK);
    diffs++;
  }
  if (want->sr != got->sr) {
    if (out) fprintf(out, "  sr: expected %04X got %04X\n", want->sr, got->sr);
    diffs++;
  }
  return diffs;
}

static int compare_memory(FILE *out, const struct byte_rec *want, int want_n,
                          const struct byte_rec *got, int got_n)
{
  int diffs = 0;
  int i = 0;
  int j = 0;
  while (i < want_n || j < got_n) {
    uint32_t addr;
    if (j >= got_n || (i < want_n && want[i].addr < got[j].addr)) {
      addr = want[i].addr;
      if (out) fprintf(out, "  mem[%06X]: expected %02X got not written\n", addr, want[i].value);
      diffs++;
      i++;
    } else if (i >= want_n || got[j].addr < want[i].addr) {
      addr = got[j].addr;
      if (out) fprintf(out, "  mem[%06X]: expected not written got %02X\n", addr, got[j].value);
      diffs++;
      j++;
    } else {
      if (want[i].value != got[j].value) {
        if (out) fprintf(out, "  mem[%06X]: expected %02X got %02X\n", want[i].addr, want[i].value, got[j].value);
        diffs++;
      }
      i++;
      j++;
    }
  }
  return diffs;
}

static int first_access_difference(void)
{
  int shared = oracle_access_len < native_access_len ? oracle_access_len : native_access_len;
  for (int i = 0; i < shared; i++) {
    const struct access_rec *want = &oracle_access[i];
    const struct access_rec *got = &native_access[i];
    if (want->addr != got->addr || want->size != got->size || want->write != got->write) return i;
    if (want->write && want->value != got->value) return i;
  }
  if (oracle_access_len != native_access_len) return shared;
  return -1;
}

static void print_access_log(FILE *out, const char *side, const struct access_rec *log, int n, int diff_at)
{
  int shown = n < ACCESS_REPORT_MAX ? n : ACCESS_REPORT_MAX;
  fprintf(out, "  access %s: %d cycles\n", side, n);
  for (int i = 0; i < shown; i++) {
    fprintf(out, "    %s[%d] %s%d @%06X", i == diff_at ? ">>" : "  ", i,
            log[i].write ? "W" : "R", log[i].size * 8, log[i].addr);
    if (log[i].write) fprintf(out, "=%0*X", log[i].size * 2, log[i].value);
    fprintf(out, "\n");
  }
  if (shown < n) fprintf(out, "    ... %d more\n", n - shown);
}

static void print_access_difference(FILE *out, int diff_at)
{
  if (diff_at >= 0) {
    fprintf(out, "  access: first difference at cycle %d (oracle %d cycles, native %d cycles)\n",
            diff_at, oracle_access_len, native_access_len);
  }
  print_access_log(out, "oracle (Musashi)", oracle_access, oracle_access_len, diff_at);
  print_access_log(out, "native (generated C)", native_access, native_access_len, diff_at);
}

static void print_case_header(const struct difftest_case *tc, int state_index, int states,
                              const struct start_state *st, const char *disasm)
{
  printf("FAIL case %s (family %s)\n", tc->name, tc->family);
  printf("  bytes:");
  for (int i = 0; i < tc->len; i++) printf(" %02X", tc->bytes[i]);
  printf("\n");
  printf("  disasm: %s\n", disasm);
  printf("  state: %d of %d\n", state_index, states);
  printf("  start: d0=%08X d1=%08X d2=%08X d3=%08X d4=%08X d5=%08X d6=%08X d7=%08X\n",
         st->d[0], st->d[1], st->d[2], st->d[3], st->d[4], st->d[5], st->d[6], st->d[7]);
  printf("  start: a0=%08X a1=%08X a2=%08X a3=%08X a4=%08X a5=%08X a6=%08X a7=%08X\n",
         st->a[0], st->a[1], st->a[2], st->a[3], st->a[4], st->a[5], st->a[6], st->a[7]);
  printf("  start: ccr XNZVC=%d%d%d%d%d imask=%d usp=%08X\n",
         (st->ccr >> 4) & 1, (st->ccr >> 3) & 1, (st->ccr >> 2) & 1, (st->ccr >> 1) & 1, st->ccr & 1,
         st->imask, st->usp);
}

static int check_state(const struct difftest_case *tc, int state_index, int states,
                       const char *disasm, int *skipped)
{
  struct start_state st;
  struct run_result want, got;
  uint8_t saved[MAX_CASE_LEN];
  int want_n, got_n;
  int want_exception;
  int musashi_cycles = 0;
  int64_t charged_clocks = 0;
  int cycles_ok = 1;
  int access_ok = 1;
  int access_diff = -1;
  int base = 0;
  int expected_extra = 0;
  int64_t expected_clocks = 0;

  *skipped = 0;
  make_state(state_index, opcode_is_byte_size((uint16_t)((tc->bytes[0] << 8) | tc->bytes[1])), &st);

  for (int i = 0; i < tc->len; i++) {
    saved[i] = mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK];
    mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK] = tc->bytes[i];
  }

  write_log_len = 0;
  run_musashi(&st, &want, &musashi_cycles);
  want_exception = reference_exception_vector(&want, tc->len);
  want_n = collect_bytes(want_bytes);
  undo_writes();

  write_log_len = 0;
  run_test(tc, &st, &got, &charged_clocks);
  got_n = collect_bytes(got_bytes);
  undo_writes();

  for (int i = 0; i < tc->len; i++) mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK] = saved[i];

  if (test_trapped && !strcmp(trap_reason, "left supervisor mode") && !(want.sr & 0x2000)) {
    *skipped = 1;
    return 1;
  }

  if (check_cycles && want_exception < 0 && !test_trapped) {
    base = m68ki_cycles[0][(unsigned)((tc->bytes[0] << 8) | tc->bytes[1])];
    expected_extra = musashi_cycles - base;
    expected_clocks = (int64_t)expected_extra * CPU_CYCLE_CLOCKS;
    cycles_ok = charged_clocks == expected_clocks;
  }

  if (check_access && want_exception < 0 && !test_trapped) {
    access_diff = first_access_difference();
    access_ok = access_diff < 0;
  }

  if (compare_registers(NULL, &want, &got, want_exception, test_trapped) == 0 &&
      (want_exception >= 0 || compare_memory(NULL, want_bytes, want_n, got_bytes, got_n) == 0) &&
      cycles_ok && access_ok)
    return 1;

  if (reported_states < max_report) {
    reported_states++;
    print_case_header(tc, state_index, states, &st, disasm);
    compare_registers(stdout, &want, &got, want_exception, test_trapped);
    if (want_exception < 0 && !test_trapped)
      compare_memory(stdout, want_bytes, want_n, got_bytes, got_n);
    if (!access_ok) print_access_difference(stdout, access_diff);
    if (!cycles_ok) {
      printf("  cycles: expected extra %d cpu cycles got extra %d cpu cycles"
             " (base %d, musashi used %d, charged %lld master clocks, expected %lld)\n",
             expected_extra, (int)(charged_clocks / CPU_CYCLE_CLOCKS), base, musashi_cycles,
             (long long)charged_clocks, (long long)expected_clocks);
    }
  }
  return 0;
}

static struct family_stat *family_for(const char *name)
{
  for (int i = 0; i < family_count; i++) {
    if (!strcmp(families[i].name, name)) return &families[i];
  }
  if (family_count == FAMILY_CAP) {
    fprintf(stderr, "difftest: too many families\n");
    exit(2);
  }
  families[family_count].name = name;
  families[family_count].cases = 0;
  families[family_count].failed = 0;
  families[family_count].skipped = 0;
  return &families[family_count++];
}

static void init_memory(void)
{
  for (uint32_t i = 0; i < MEM_SIZE; i++) mem[i] = (uint8_t)rnd32();
  for (uint32_t i = 2; i < 256; i++) {
    uint32_t addr = 4 * i;
    uint32_t vector = VECTOR_BASE + 4 * i;
    mem[addr] = (uint8_t)(vector >> 24);
    mem[addr + 1] = (uint8_t)(vector >> 16);
    mem[addr + 2] = (uint8_t)(vector >> 8);
    mem[addr + 3] = (uint8_t)vector;
  }
}

static void usage(const char *program)
{
  fprintf(stderr, "usage: %s [--states N] [--seed S] [--max-report K] [--check-cycles]"
                  " [--check-access] [--odd-addresses] [--vary-imask]\n", program);
}

int main(int argc, char **argv)
{
  int states = 64;
  int seed = 1;

  for (int i = 1; i < argc; i++) {
    if (!strcmp(argv[i], "--states") && i + 1 < argc) {
      states = atoi(argv[++i]);
    } else if (!strcmp(argv[i], "--seed") && i + 1 < argc) {
      seed = (int)strtoul(argv[++i], NULL, 0);
    } else if (!strcmp(argv[i], "--max-report") && i + 1 < argc) {
      max_report = atoi(argv[++i]);
    } else if (!strcmp(argv[i], "--check-cycles")) {
      check_cycles = 1;
    } else if (!strcmp(argv[i], "--check-access")) {
      check_access = 1;
    } else if (!strcmp(argv[i], "--odd-addresses")) {
      odd_addresses = 1;
    } else if (!strcmp(argv[i], "--vary-imask")) {
      vary_imask = 1;
    } else {
      usage(argv[0]);
      return 2;
    }
  }
  if (states < 1) states = 1;
  if (max_report < 0) max_report = 0;

  rng_state = (uint32_t)seed ? (uint32_t)seed : 0x9E3779B9u;
  seed_in_use = rng_state;
  init_memory();

  m68k_init();
  m68k_set_cpu_type(M68K_CPU_TYPE_68000);
  m68k_timing_install();
  m68k_pulse_reset();

  int total_cases = 0;
  int total_failed = 0;

  for (int ci = 0; ci < difftest_case_count; ci++) {
    const struct difftest_case *tc = &difftest_cases[ci];
    struct family_stat *fs = family_for(tc->family);
    char disasm[256] = "";
    uint8_t saved[MAX_CASE_LEN];

    for (int i = 0; i < tc->len; i++) {
      saved[i] = mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK];
      mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK] = tc->bytes[i];
    }
    m68k_disassemble(disasm, OPCODE_ADDR, M68K_CPU_TYPE_68000);
    for (int i = 0; i < tc->len; i++) mem[(OPCODE_ADDR + (uint32_t)i) & MEM_MASK] = saved[i];

    int case_failed = 0;
    for (int si = 0; si < states; si++) {
      int skipped = 0;
      if (!check_state(tc, si, states, disasm, &skipped)) case_failed = 1;
      if (skipped) fs->skipped++;
    }

    fs->cases++;
    total_cases++;
    if (case_failed) {
      fs->failed++;
      total_failed++;
    }
  }

  printf("seed: %u\n", (unsigned)seed_in_use);
  for (int i = 0; i < family_count; i++) {
    printf("family %s: cases=%d failed=%d skipped_states=%d\n",
           families[i].name, families[i].cases, families[i].failed, families[i].skipped);
  }
  printf("total: cases=%d failed=%d\n", total_cases, total_failed);
  for (int i = 0; i < family_count; i++) {
    printf("SUMMARY family=%s cases=%d states_per_case=%d case_pass=%d case_fail=%d cycles_checked=%d"
           " access_checked=%d odd_addresses=%d imask_varied=%d seed=%u\n",
           families[i].name, families[i].cases, states,
           families[i].cases - families[i].failed, families[i].failed, check_cycles,
           check_access, odd_addresses, vary_imask, (unsigned)seed_in_use);
  }

  if (total_failed == 0 && total_cases > 0) {
    printf("PASS: difftest\n");
    return 0;
  }
  printf("FAIL: difftest failed_cases=%d\n", total_failed);
  return 1;
}
