#define M68K_TRACE 1
#include "m68k.h"
#include "bus.h"
#include "trace.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

extern struct trace m68k_trace_state;

#define TEST_INSN(pc_, cost_) do { \
  c->cycles += c->pending; \
  c->pending = 0; \
  if (c->cycles >= c->cycle_end && m68k_sync(c, (pc_))) { \
    printf("NOT OK %s: unexpected unwind at %06X\n", cur_name, (unsigned)(pc_)); \
    return 1; \
  } \
  c->insn_pc = (pc_); \
  M68K_TRACE_HOOK(c, (pc_)); \
  c->pending = (cost_); \
} while (0);

static const char *cur_name;
static int failures;

#define REQUIRE(cond, msg) do { \
  if (!(cond)) { printf("NOT OK %s: %s\n", cur_name, msg); return 1; } \
} while (0)

static void clear_cpu(struct cpu *c)
{
  memset(c, 0, sizeof *c);
  c->refresh_deadline = INT64_MAX;
}

enum { IO_R8, IO_R16, IO_W8, IO_W16 };
struct io_rec { int kind; uint32_t addr; uint16_t value; };

static struct io_rec io_recs[16];
static int64_t io_cycles[16];
static int io_n;

static void io_record(int kind, uint32_t addr, uint16_t value)
{
  if (io_n < 16) {
    io_recs[io_n].kind = kind;
    io_recs[io_n].addr = addr;
    io_recs[io_n].value = value;
  }
  io_n++;
}

static void io_reset(void)
{
  io_n = 0;
}

uint8_t io_read8(uint32_t addr)
{
  io_record(IO_R8, addr, (uint16_t)(addr & 0xFF));
  return (uint8_t)(addr & 0xFF);
}

uint16_t io_read16(uint32_t addr)
{
  if (io_n < 16) io_cycles[io_n] = g_cpu.cycles;
  io_record(IO_R16, addr, (uint16_t)addr);
  return (uint16_t)addr;
}

void io_write8(uint32_t addr, uint8_t value)
{
  io_record(IO_W8, addr, value);
}

void io_write16(uint32_t addr, uint16_t value)
{
  io_record(IO_W16, addr, value);
}

static int hw_sync_calls;
static int64_t hw_sync_cycles;
static int64_t hw_sync_at[8];
static int hw_sync_irq[8];
static int64_t hw_sync_advance[8];
static int ack_calls;
static int ack_level;
static int64_t ack_cycles[8];
static int ack_levels[8];

static void plan_sync(int call, int level, int64_t advance)
{
  hw_sync_irq[call - 1] = level;
  hw_sync_advance[call - 1] = advance;
}

static void reset_events(void)
{
  hw_sync_calls = 0;
  hw_sync_cycles = -1;
  ack_calls = 0;
  ack_level = -1;
  memset(hw_sync_at, 0, sizeof hw_sync_at);
  memset(hw_sync_irq, 0, sizeof hw_sync_irq);
  memset(hw_sync_advance, 0, sizeof hw_sync_advance);
  memset(ack_cycles, 0, sizeof ack_cycles);
  memset(ack_levels, 0, sizeof ack_levels);
}

void hw_sync(struct cpu *c)
{
  int index = hw_sync_calls;
  hw_sync_calls++;
  hw_sync_cycles = c->cycles;
  if (index < 8) {
    hw_sync_at[index] = c->cycles;
    if (hw_sync_irq[index]) {
      c->irq = (uint8_t)hw_sync_irq[index];
      hw_sync_irq[index] = 0;
    }
    if (hw_sync_advance[index]) {
      c->cycle_end = c->cycles + hw_sync_advance[index];
      hw_sync_advance[index] = 0;
    }
  }
}

void hw_irq_ack(struct cpu *c, int level)
{
  int index = ack_calls;
  ack_calls++;
  ack_level = level;
  if (index < 8) {
    ack_cycles[index] = c->cycles;
    ack_levels[index] = level;
  }
  c->irq = 0;
}

static int handler_runs;
static int handler_expect;
static int handler_ok;
static int other_runs;

static void f_handler(struct cpu *c)
{
  handler_runs++;
  if (handler_expect) {
    handler_ok = c->imask == 6
              && c->a[7] == 0xFFFFFDFA
              && rd16(c->a[7]) == 0x2315
              && rd32(c->a[7] + 2) == 0x00001234
              && c->cycles == 1406
              && ack_calls == 1
              && ack_level == 6;
  }
  m68k_set_sr(c, rd16(c->a[7]));
  c->a[7] += 2;
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
}

static void f_other(struct cpu *c)
{
  (void)c;
  other_runs++;
}

static int irq_seq_runs;
static int64_t irq_seq_seen;

static void f_irq_seq(struct cpu *c)
{
  irq_seq_runs++;
  irq_seq_seen = c->cycles;
  INSN(0x001100u, 28);
  uint16_t sr = rd16(c->a[7]);
  uint32_t pc = rd32(c->a[7] + 2);
  c->a[7] += 6;
  INSN(0x001102u, 140);
  m68k_set_sr(c, sr);
  c->pc = pc;
}

static int rts_runs;

static void f_rts(struct cpu *c)
{
  rts_runs++;
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
}

static int h6_runs;
static int h4_runs;
static uint32_t h4_stacked_pc;
static int r2_runs;
static int r2_entry_syncs;
static int r2_after_first_syncs;
static int far_runs;

static int rewrite_runs;
static uint32_t rewrite_new_pc;
static int pea_handler_runs;
static int pea_rte_runs;

static void handler_return(struct cpu *c)
{
  uint16_t sr = rd16(c->a[7]);
  c->a[7] += 2;
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
  m68k_set_sr(c, sr);
}

static void f_h6(struct cpu *c)
{
  h6_runs++;
  INSN(0x005000u, 140);
  handler_return(c);
}

static void f_h4(struct cpu *c)
{
  h4_runs++;
  h4_stacked_pc = rd32(c->a[7] + 2);
  INSN(0x005100u, 0);
  handler_return(c);
}

static void f_r2(struct cpu *c)
{
  r2_runs++;
  r2_entry_syncs = hw_sync_calls;
  INSN(0x005200u, 28);
  r2_after_first_syncs = hw_sync_calls;
  INSN(0x005202u, 56);
  handler_return(c);
}

static void f_far(struct cpu *c)
{
  far_runs++;
  INSN(0x005300u, 0);
  handler_return(c);
}

static void f_rewrite(struct cpu *c)
{
  rewrite_runs++;
  INSN(0x005400u, 140);
  c->a[7] += 6;
  c->pc = rewrite_new_pc;
  c->irq = 6;
}

static void f_rewrite_quiet(struct cpu *c)
{
  rewrite_runs++;
  c->pending = 140;
  c->a[7] += 6;
  c->pc = rewrite_new_pc;
  c->irq = 6;
}

static void f_pea_handler(struct cpu *c)
{
  pea_handler_runs++;
  INSN(0x005600u, 140);
  c->a[7] -= 4;
  wr32(c->a[7], 0x005500);
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
}

static void f_pea_rte(struct cpu *c)
{
  pea_rte_runs++;
  INSN(0x005500u, 140);
  uint16_t sr = rd16(c->a[7]);
  c->a[7] += 2;
  c->pc = rd32(c->a[7]);
  c->a[7] += 4;
  m68k_set_sr(c, sr);
}

static int64_t probe_start;

static void f_probe(struct cpu *c)
{
  INSN(0x005800u, 28);
  probe_start = c->cycles;
  handler_return(c);
}

static void f_two_insns(struct cpu *c)
{
  INSN(0x006000u, 28);
  INSN(0x006002u, 56);
  c->pc = 0x00000BADu;
}

const struct m68k_func m68k_functab[] = {
  { 0x001000, f_other },
  { 0x001100, f_irq_seq },
  { 0x002000, f_rts },
  { 0x004284, f_handler },
  { 0x004300, f_other },
  { 0x005000, f_h6 },
  { 0x005100, f_h4 },
  { 0x005200, f_r2 },
  { 0x005300, f_far },
  { 0x005400, f_rewrite },
  { 0x005500, f_pea_rte },
  { 0x005600, f_pea_handler },
  { 0x005700, f_rewrite_quiet },
  { 0x005800, f_probe },
  { 0x006000, f_two_insns },
};
const unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];

static int test_rom(void)
{
  cur_name = "rom-read";
  memset(rom, 0, sizeof rom);
  rom_size = 0x200;
  rom[0x100] = 0x12;
  rom[0x101] = 0x34;
  rom[0x102] = 0x56;
  rom[0x103] = 0x78;
  REQUIRE(rd8(0x100) == 0x12, "rd8");
  REQUIRE(rd16(0x100) == 0x1234, "rd16");
  REQUIRE(rd32(0x100) == 0x12345678, "rd32");
  REQUIRE(rd16(0x200) == 0xFFFF, "read beyond rom image");
  wr16(0x100, 0);
  REQUIRE(rd16(0x100) == 0x1234, "write reached rom");
  return 0;
}

static int test_ram(void)
{
  cur_name = "ram";
  memset(ram, 0, sizeof ram);
  wr16(0xFFFF0010, 0xBEEF);
  REQUIRE(ram[0x10] == 0xBE && ram[0x11] == 0xEF, "wr16 bytes");
  REQUIRE(rd16(0xE00010) == 0xBEEF, "rd16 mirror");
  REQUIRE(rd16(0x00FF0010) == 0xBEEF, "rd16 masked mirror");
  wr32(0xFFFFFFFC, 0x01020304);
  REQUIRE(ram[0xFFFC] == 0x01 && ram[0xFFFD] == 0x02
          && ram[0xFFFE] == 0x03 && ram[0xFFFF] == 0x04, "wr32 bytes");
  REQUIRE(rd32(0xFFFFFC) == 0x01020304, "rd32");
  wr8(0xE12345, 0x5A);
  REQUIRE(ram[0x2345] == 0x5A, "wr8");
  REQUIRE(rd8(0xFFFF2345) == 0x5A, "rd8 mirror");
  return 0;
}

static int test_io(void)
{
  cur_name = "io-dispatch";
  io_reset();
  wr32(0xC00000, 0x12345678);
  REQUIRE(io_n == 2, "wr32 call count");
  REQUIRE(io_recs[0].kind == IO_W16 && io_recs[0].addr == 0xC00000
          && io_recs[0].value == 0x1234, "wr32 high word");
  REQUIRE(io_recs[1].kind == IO_W16 && io_recs[1].addr == 0xC00002
          && io_recs[1].value == 0x5678, "wr32 low word");

  io_reset();
  REQUIRE(rd8(0xA10003) == 0x03, "rd8 value");
  REQUIRE(io_n == 1, "rd8 call count");
  REQUIRE(io_recs[0].kind == IO_R8 && io_recs[0].addr == 0xA10003, "rd8 dispatch");

  io_reset();
  REQUIRE(rd16(0xC00004) == 0x0004, "rd16 value");
  REQUIRE(io_n == 1, "rd16 call count");
  REQUIRE(io_recs[0].kind == IO_R16 && io_recs[0].addr == 0xC00004, "rd16 dispatch");

  io_reset();
  wr16(0x800000, 0x1234);
  REQUIRE(io_n == 0, "write to open bus reached io");
  REQUIRE(rd8(0x800000) == 0xFF, "read of open bus");
  return 0;
}

static int test_reset(void)
{
  cur_name = "reset";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  c->d[0] = 0xFFFFFFFFu;
  c->pending = 123;
  c->irq = 5;
  c->usp = 0xDEADBEEF;
  m68k_reset(c);
  REQUIRE(m68k_get_sr(c) == 0x2704, "reset SR");
  REQUIRE(c->d[0] == 0xFFFFFFFFu, "reset touched a data register");
  REQUIRE(c->pending == 0, "reset leaves pending charged");
  REQUIRE(c->irq == 0, "reset leaves an interrupt pending");
  REQUIRE(c->usp == 0, "reset leaves usp set");
  return 0;
}

static int test_sr(void)
{
  cur_name = "sr";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  for (int imask = 0; imask < 8; imask++) {
    for (int flags = 0; flags < 32; flags++) {
      uint16_t value = (uint16_t)(0x2000 | (imask << 8) | flags);
      m68k_set_sr(c, value);
      REQUIRE(m68k_get_sr(c) == value, "sr round trip");
      REQUIRE(c->x <= 1 && c->n <= 1 && c->z <= 1 && c->v <= 1 && c->c <= 1,
              "flag not 0 or 1");
    }
  }
  return 0;
}

static int test_irq_entry(void)
{
  cur_name = "interrupt-entry";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  rom[0x78] = 0x00;
  rom[0x79] = 0x00;
  rom[0x7A] = 0x42;
  rom[0x7B] = 0x84;
  handler_runs = 0;
  handler_expect = 1;
  handler_ok = 0;
  reset_events();
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2315);
  c->irq = 6;
  c->cycles = 1000;
  c->cycle_end = 1000;
  int status = m68k_irq(c, 0x00001234);
  REQUIRE(status == 0, "m68k_irq did not report continue");
  REQUIRE(handler_runs == 1, "handler did not run once");
  REQUIRE(handler_ok, "handler saw wrong state");
  REQUIRE(ack_calls == 1 && ack_level == 6, "hw_irq_ack level");
  REQUIRE(c->a[7] == 0xFFFFFE00, "a7 not restored");
  REQUIRE(m68k_get_sr(c) == 0x2315, "sr not restored");
  REQUIRE(c->pc == 0x1234, "pc not restored");
  handler_expect = 0;
  return 0;
}

static int test_sync(void)
{
  cur_name = "sync";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  handler_expect = 0;
  handler_runs = 0;
  reset_events();
  m68k_set_sr(c, 0x2303);
  c->a[7] = 0xFFFFFE00;
  c->irq = 0;
  REQUIRE(m68k_sync(c, 0x00002000) == 0, "sync reported unwound");
  REQUIRE(hw_sync_calls == 1, "hw_sync not called once");
  REQUIRE(handler_runs == 0, "handler ran without irq");

  reset_events();
  handler_runs = 0;
  plan_sync(1, 6, 0);
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2303);
  REQUIRE(m68k_sync(c, 0x00002000) == 0, "sync reported unwound");
  REQUIRE(hw_sync_calls == 1, "hw_sync not called once with irq");
  REQUIRE(handler_runs == 1, "handler did not run exactly once");
  REQUIRE(c->pc == 0x2000, "pc not restored");
  return 0;
}

static int test_deferred_charge(void)
{
  cur_name = "deferred-charge";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  c->cycle_end = (int64_t)1 << 60;
  TEST_INSN(0x001000u, 28);
  TEST_INSN(0x001002u, 56);
  io_reset();
  (void)rd16(0xC00004);
  REQUIRE(io_n == 1, "hardware access count");
  REQUIRE(io_cycles[0] == 28, "hardware saw the instruction end time");
  REQUIRE(c->cycles == 28 && c->pending == 56, "cycle split");
  REQUIRE(c->cycles + c->pending == 84, "total after two instructions");
  TEST_INSN(0x001004u, 0);
  REQUIRE(c->cycles == 84 && c->pending == 0, "third instruction charged the second");
  return 0;
}

static int test_sync_boundary(void)
{
  cur_name = "sync-boundary";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  reset_events();
  c->cycle_end = 70;
  TEST_INSN(0x002000u, 70);
  REQUIRE(hw_sync_calls == 0, "sync before the deadline");
  TEST_INSN(0x002002u, 70);
  REQUIRE(hw_sync_calls == 1, "no sync at the instruction that reaches the deadline");
  REQUIRE(hw_sync_cycles == 70, "sync did not see the previous instruction charged");
  return 0;
}

static int test_irq_charge(void)
{
  cur_name = "irq-charge";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  rom[0x70] = 0x00;
  rom[0x71] = 0x00;
  rom[0x72] = 0x11;
  rom[0x73] = 0x00;
  reset_events();
  plan_sync(1, 4, 0);
  irq_seq_runs = 0;
  irq_seq_seen = -1;
  c->s = 1;
  c->imask = 0;
  c->a[7] = 0xFFFFFE00;
  c->cycle_end = 70;
  TEST_INSN(0x002200u, 70);
  TEST_INSN(0x002202u, 70);
  REQUIRE(irq_seq_runs == 1, "handler did not run");
  REQUIRE(irq_seq_seen == 420, "handler start time");
  REQUIRE(c->cycles == 588, "interrupt sequence charge");
  REQUIRE(c->pending == 70, "interrupted instruction cost");
  REQUIRE(c->cycles + c->pending == 658, "total charge");
  REQUIRE(c->pc == 0x002202, "rte return pc");
  return 0;
}

static void write_vector(int level, uint32_t address)
{
  if (rom_size < 0x100) rom_size = 0x100;
  uint32_t offset = 0x60u + 4u * (uint32_t)level;
  rom[offset] = (uint8_t)(address >> 24);
  rom[offset + 1] = (uint8_t)(address >> 16);
  rom[offset + 2] = (uint8_t)(address >> 8);
  rom[offset + 3] = (uint8_t)address;
}

static int test_irq_returns_continue(void)
{
  cur_name = "irq-return-reports-continue";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(4, 0x001100);
  reset_events();
  plan_sync(1, 4, 0);
  irq_seq_runs = 0;
  irq_seq_seen = -1;
  c->s = 1;
  c->imask = 0;
  c->a[7] = 0xFFFFFE00;
  c->cycles = 0;
  c->cycle_end = 70;
  c->pending = 70;
  int status = m68k_sync(c, 0x002200);
  REQUIRE(status == 0, "m68k_sync did not report continue");
  REQUIRE(irq_seq_runs == 1, "handler did not run");
  REQUIRE(irq_seq_seen == 420, "handler start time");
  REQUIRE(c->cycles == 588, "interrupt sequence charge");
  REQUIRE(c->pending == 0, "handler cost not flushed");
  REQUIRE(c->pc == 0x002200, "return pc");
  return 0;
}

static int test_irq_rewritten_pc_reports_unwound(void)
{
  cur_name = "irq-rewritten-pc-reports-unwound";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005400);
  reset_events();
  rewrite_runs = 0;
  rewrite_new_pc = 0x003000;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->irq = 6;
  c->cycles = 70;
  c->cycle_end = 70;
  c->pending = 56;
  int status = m68k_sync(c, 0x00002000);
  REQUIRE(status == 1, "m68k_sync did not report unwound");
  REQUIRE(rewrite_runs == 1, "handler did not run once");
  REQUIRE(c->pc == 0x003000, "pc is not the rewritten exception pc");
  REQUIRE(c->pending == 140, "rte cost was flushed");
  REQUIRE(c->cycles == 490, "cycles changed after the unwind");
  REQUIRE(ack_calls == 1, "a second interrupt was accepted");
  REQUIRE(c->irq == 6, "line is no longer asserted");
  REQUIRE(c->jump_kind == 'u' && c->jump_from == 0x005400,
          "trap does not point at the rte");
  return 0;
}

static int test_irq_pea_rts_not_unwound(void)
{
  cur_name = "irq-pea-rts-not-unwound";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005600);
  reset_events();
  pea_handler_runs = 0;
  pea_rte_runs = 0;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->irq = 6;
  c->cycles = 1000;
  c->cycle_end = 1000;
  int status = m68k_irq(c, 0x00001234);
  REQUIRE(status == 0, "m68k_irq did not report continue");
  REQUIRE(pea_handler_runs == 1, "handler did not run");
  REQUIRE(pea_rte_runs == 1, "rte target did not run");
  REQUIRE(c->pc == 0x00001234, "return pc");
  REQUIRE(c->a[7] == 0xFFFFFE00, "a7 not restored");
  return 0;
}

static int test_irq_in_insn_unwound(void)
{
  cur_name = "irq-in-insn-unwound";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005400);
  reset_events();
  rewrite_runs = 0;
  rewrite_new_pc = 0x003000;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->irq = 6;
  c->cycles = 1000;
  c->cycle_end = 1000;
  int status = m68k_irq_in_insn(c, 0x00001234);
  REQUIRE(status == 1, "m68k_irq_in_insn did not report unwound");
  REQUIRE(rewrite_runs == 1, "handler did not run once");
  REQUIRE(c->pc == 0x003000, "pc is not the rewritten exception pc");
  REQUIRE(c->pending == 140, "rte cost was flushed");
  REQUIRE(c->cycles == 1406, "interrupt entry charge");
  REQUIRE(ack_calls == 1, "ack count");
  return 0;
}

static int test_insn_returns_before_interrupted_insn(void)
{
  cur_name = "insn-returns-before-interrupted-insn";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005700);
  reset_events();
  rewrite_runs = 0;
  rewrite_new_pc = 0x003000;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->irq = 6;
  c->cycles = 0;
  c->cycle_end = 28;
  c->pending = 0;
  m68k_trace_state.index = 0;
  f_two_insns(c);
  REQUIRE(rewrite_runs == 1, "handler did not run");
  REQUIRE(c->insn_pc == 0x006000, "interrupted instruction was recorded");
  REQUIRE(m68k_trace_state.index == 1, "interrupted instruction was traced");
  REQUIRE(c->pending == 140, "handler cost lost");
  REQUIRE(c->pc == 0x003000, "pc is not the rewritten exception pc");
  return 0;
}

static int test_irq_resync_after_handler(void)
{
  cur_name = "irq-resync-after-handler";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005000);
  write_vector(4, 0x005100);
  reset_events();
  plan_sync(1, 6, 0);
  plan_sync(2, 4, 0);
  h6_runs = 0;
  h4_runs = 0;
  h4_stacked_pc = 0;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->cycles = 70;
  c->cycle_end = 70;
  REQUIRE(m68k_sync(c, 0x00002000) == 0, "sync reported unwound");
  REQUIRE(h6_runs == 1, "level 6 handler runs once");
  REQUIRE(h4_runs == 1, "level 4 handler runs after the first handler returns");
  REQUIRE(hw_sync_calls == 2, "hw_sync not called again after the handler");
  REQUIRE(hw_sync_at[0] == 70, "first sync time");
  REQUIRE(hw_sync_at[1] == 560, "second sync time");
  REQUIRE(h4_stacked_pc == 0x00002000,
          "second handler must return to the interrupted instruction");
  REQUIRE(c->pc == 0x00002000, "sync returns with the interrupted pc");
  return 0;
}

static int test_irq_no_sync_before_first_handler_insn(void)
{
  cur_name = "irq-no-sync-before-first-handler-insn";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005200);
  reset_events();
  plan_sync(1, 6, 100);
  plan_sync(2, 0, 3420);
  r2_runs = 0;
  r2_entry_syncs = -1;
  r2_after_first_syncs = -1;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->cycles = 70;
  c->cycle_end = 70;
  REQUIRE(m68k_sync(c, 0x00001000) == 0, "sync reported unwound");
  REQUIRE(r2_runs == 1, "handler did not run");
  REQUIRE(r2_entry_syncs == 1, "sync before the handler's first instruction");
  REQUIRE(r2_after_first_syncs == 1, "sync at the handler's first instruction");
  REQUIRE(hw_sync_calls == 2, "sync count inside the handler");
  REQUIRE(hw_sync_at[1] == 448, "second sync time");
  REQUIRE(c->cycle_end == 448 + 3420, "cycle_end not taken from the second sync");
  return 0;
}

static int test_irq_far_event_keeps_cycle_end(void)
{
  cur_name = "irq-far-event-keeps-cycle-end";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  write_vector(6, 0x005300);
  reset_events();
  plan_sync(1, 6, 400);
  far_runs = 0;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->cycles = 70;
  c->cycle_end = 70;
  REQUIRE(m68k_sync(c, 0x00001000) == 0, "sync reported unwound");
  REQUIRE(far_runs == 1, "handler did not run");
  REQUIRE(hw_sync_calls == 1, "sync inside the handler for a far event");
  REQUIRE(c->cycle_end == 470, "a far event deadline must not move");
  return 0;
}

static const int64_t entry_by_phase[10] = {
  350, 413, 406, 399, 392, 385, 378, 371, 364, 357,
};

static void prepare_probe_irq(struct cpu *c, int level, int64_t at)
{
  clear_cpu(c);
  write_vector(level, 0x005800);
  reset_events();
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2000);
  c->irq = (uint8_t)level;
  c->cycles = at;
  c->cycle_end = (int64_t)1 << 60;
  probe_start = -1;
}

static int test_irq_entry_phase(void)
{
  cur_name = "irq-entry-phase";
  struct cpu *c = &g_cpu;
  char msg[96];
  for (int level = 4; level <= 6; level += 2) {
    for (int phase = 0; phase < 10; phase++) {
      int64_t at = 700 + 7 * phase;
      prepare_probe_irq(c, level, at);
      REQUIRE(m68k_irq(c, 0x00001234) == 0, "m68k_irq did not report continue");
      snprintf(msg, sizeof msg, "level %d start %lld entry %lld", level, (long long)at,
               (long long)(probe_start - at));
      REQUIRE(probe_start - at == entry_by_phase[phase], msg);
      REQUIRE(c->cycles == probe_start + 28, "handler cost");
    }
  }
  static const int64_t same_phase[][2] = {
    { 703, 350 }, { 704, 350 }, { 706, 350 }, { 707, 413 }, { 70000, 350 },
  };
  for (unsigned i = 0; i < sizeof same_phase / sizeof same_phase[0]; i++) {
    prepare_probe_irq(c, 6, same_phase[i][0]);
    REQUIRE(m68k_irq(c, 0x00001234) == 0, "m68k_irq did not report continue");
    snprintf(msg, sizeof msg, "start %lld entry %lld", (long long)same_phase[i][0],
             (long long)(probe_start - same_phase[i][0]));
    REQUIRE(probe_start - same_phase[i][0] == same_phase[i][1], msg);
  }
  return 0;
}

static int test_irq_entry_phase_in_sr_write(void)
{
  cur_name = "irq-entry-phase-in-sr-write";
  struct cpu *c = &g_cpu;
  static const int64_t total[10] = { 462, 525, 518, 511, 504, 497, 490, 483, 476, 469 };
  char msg[96];
  for (int phase = 0; phase < 10; phase++) {
    int64_t at = 700 + 7 * phase;
    prepare_probe_irq(c, 6, at);
    c->pending = 112;
    REQUIRE(m68k_irq_in_insn(c, 0x00001234) == 0, "m68k_irq_in_insn did not report continue");
    snprintf(msg, sizeof msg, "move.w #$2500,sr at %lld: %lld", (long long)at,
             (long long)(probe_start - at));
    REQUIRE(probe_start - at == total[phase], msg);
  }
  static const int64_t refresh_first[][2] = { { 700, 560 }, { 707, 553 } };
  for (unsigned i = 0; i < 2; i++) {
    int64_t at = refresh_first[i][0];
    prepare_probe_irq(c, 6, at);
    m68k_set_sr(c, 0x2700);
    c->cycle_end = at;
    c->refresh_deadline = at;
    TEST_INSN(0x0004C6u, 112);
    m68k_set_sr(c, 0x2500);
    REQUIRE(m68k_irq_in_insn(c, 0x000004CA) == 0, "m68k_irq_in_insn did not report continue");
    c->cycles += c->pending;
    snprintf(msg, sizeof msg, "refresh due at %lld: delta %lld", (long long)at,
             (long long)(c->cycles - at));
    REQUIRE(c->cycles - at == refresh_first[i][1], msg);
  }
  return 0;
}

static int test_irq_before_refresh(void)
{
  cur_name = "irq-before-refresh";
  struct cpu *c = &g_cpu;
  prepare_probe_irq(c, 6, 700);
  c->imask = 0;
  c->cycle_end = 700;
  REQUIRE(m68k_sync(c, 0x00001234) == 0, "sync reported unwound");
  REQUIRE(probe_start == 1050, "handler start without a refresh");
  REQUIRE(c->cycles == 1078, "delta 378 without a refresh");

  prepare_probe_irq(c, 6, 700);
  c->imask = 0;
  c->cycle_end = 700;
  c->refresh_deadline = 700;
  REQUIRE(m68k_sync(c, 0x00001234) == 0, "sync reported unwound");
  REQUIRE(probe_start == 1064, "the refresh lands at the handler's first instruction");
  REQUIRE(c->cycles == 1092, "delta 392: entry at phase 0, then the refresh");
  REQUIRE(c->refresh_deadline == 1050 + 896, "deadline from the handler's start");
  return 0;
}

static int test_refresh_charge(void)
{
  cur_name = "refresh-charge";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  reset_events();
  c->imask = 7;
  c->refresh_deadline = 0;
  TEST_INSN(0x001000u, 28);
  c->cycles += c->pending;
  c->pending = 0;
  REQUIRE(c->cycles == 42, "NOP at 0 with the refresh due ends at 42");
  REQUIRE(c->refresh_deadline == 896, "deadline from the pre-charge time");

  c->cycles = 895;
  c->cycle_end = 0;
  TEST_INSN(0x001000u, 28);
  c->cycles += c->pending;
  c->pending = 0;
  REQUIRE(c->cycles == 923, "NOP at 895 does not charge");

  c->cycles = 896;
  c->cycle_end = 0;
  TEST_INSN(0x001000u, 28);
  c->cycles += c->pending;
  c->pending = 0;
  REQUIRE(c->cycles == 938, "NOP at 896 charges");
  REQUIRE(c->refresh_deadline == 1792, "next deadline");
  return 0;
}

static int test_refresh_skip(void)
{
  cur_name = "refresh-skip";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  c->cycles = 3368736;
  c->refresh_deadline = 3369282;
  m68k_refresh_skip(c, 15 * 56);
  REQUIRE(c->refresh_deadline == 3370178, "movem.l of 15 registers moves the deadline");
  c->cycles = 3369660;
  c->cycle_end = 0;
  reset_events();
  c->imask = 7;
  TEST_INSN(0x00028Eu, 112);
  REQUIRE(c->cycles == 3369660, "no refresh at the next instruction");

  c->cycles = 1000;
  c->refresh_deadline = 1841;
  m68k_refresh_skip(c, 840);
  REQUIRE(c->refresh_deadline == 1841, "S + X below the deadline keeps it");
  m68k_refresh_skip(c, 841);
  REQUIRE(c->refresh_deadline == 1841 + 896, "S + X at the deadline moves it");
  return 0;
}

static int test_divide_cycles(void)
{
  cur_name = "divide-cycles";
  static const uint32_t divu[][3] = {
    { 0x00000000, 0x0001, 136 }, { 0x00000001, 0x0001, 136 }, { 0x00000002, 0x0001, 134 },
    { 0x00000003, 0x0001, 134 }, { 0x0000000F, 0x0001, 130 }, { 0x000000FF, 0x0001, 122 },
    { 0x00000100, 0x0001, 134 }, { 0x0000FFFF, 0x0001, 106 }, { 0x00000000, 0x0002, 136 },
    { 0x00000001, 0x0002, 136 }, { 0x0000FFFF, 0x0002, 108 }, { 0x00010000, 0x0002, 134 },
    { 0x00000000, 0x0003, 136 }, { 0x00000000, 0xFFFF, 136 }, { 0x0000FFFF, 0x0000, 38 },
    { 0x80000000, 0x0000, 38 }, { 0x0000FFFF, 0xFFFF, 136 }, { 0x00010000, 0xFFFF, 136 },
    { 0x7FFFFFFF, 0xFFFF, 134 }, { 0x80000000, 0xFFFF, 132 }, { 0xFFFFFFFF, 0xFFFF, 10 },
    { 0x12345678, 0x1000, 10 }, { 0x0000FFFF, 0x8000, 136 }, { 0x00010000, 0x1234, 130 },
    { 0x00010000, 0x0002, 134 }, { 0x00000006, 0x0003, 134 }, { 0x0000000A, 0x0003, 134 },
    { 0x00000064, 0x0003, 134 }, { 0x00001000, 0x0007, 130 }, { 0x00001234, 0x0000, 38 },
    { 0x00010000, 0x0000, 38 },
  };
  static const uint32_t divs[][3] = {
    { 0x00000000, 0x0001, 150 }, { 0x00000001, 0x0001, 150 }, { 0x00000002, 0x0001, 148 },
    { 0x00000003, 0x0001, 148 }, { 0x0000000F, 0x0001, 144 }, { 0x000000FF, 0x0001, 136 },
    { 0x00000100, 0x0001, 148 }, { 0x0000FFFF, 0x0001, 120 }, { 0x00000000, 0x0002, 150 },
    { 0x00000001, 0x0002, 150 }, { 0x0000FFFF, 0x0002, 122 }, { 0x00010000, 0x0002, 148 },
    { 0x00000000, 0x0003, 150 }, { 0x00000006, 0x0003, 148 }, { 0x0000000A, 0x0003, 148 },
    { 0x00000064, 0x0003, 148 }, { 0x00001000, 0x0007, 144 }, { 0x0000FFFF, 0xFFFF, 122 },
    { 0x00010000, 0xFFFF, 16 }, { 0x7FFFFFFF, 0xFFFF, 16 }, { 0x80000000, 0xFFFF, 154 },
    { 0xFFFFFFFF, 0xFFFF, 154 }, { 0xFFFFFFF0, 0x0002, 154 }, { 0x0000FFFF, 0x8000, 152 },
    { 0x80000000, 0x0001, 156 }, { 0x80000001, 0x0001, 18 }, { 0x80000000, 0x0002, 156 },
    { 0x80000000, 0x0003, 140 }, { 0x80000000, 0x7FFF, 126 }, { 0x80000000, 0x8000, 154 },
    { 0x00001234, 0x0000, 38 }, { 0x0000FFFF, 0x0000, 38 }, { 0x12345678, 0x0000, 38 },
  };
  char msg[96];
  for (unsigned i = 0; i < sizeof divu / sizeof divu[0]; i++) {
    unsigned cycles = m68k_divu_cycles(divu[i][0], (uint16_t)divu[i][1]);
    snprintf(msg, sizeof msg, "divu %08X / %04X = %u, expected %u", divu[i][0], divu[i][1],
             cycles, divu[i][2]);
    REQUIRE(cycles == divu[i][2], msg);
  }
  for (unsigned i = 0; i < sizeof divs / sizeof divs[0]; i++) {
    unsigned cycles = m68k_divs_cycles(divs[i][0], (uint16_t)divs[i][1]);
    snprintf(msg, sizeof msg, "divs %08X / %04X = %u, expected %u", divs[i][0], divs[i][1],
             cycles, divs[i][2]);
    REQUIRE(cycles == divs[i][2], msg);
  }
  return 0;
}

static int test_muls_cycles(void)
{
  cur_name = "muls-cycles";
  static const unsigned sweep[][2] = {
    { 0x0000, 38 }, { 0x0001, 42 }, { 0x0002, 42 }, { 0x0003, 42 }, { 0x0004, 42 },
    { 0x0005, 46 }, { 0x0007, 42 }, { 0x0010, 42 }, { 0x00FF, 42 }, { 0x0155, 58 },
    { 0x8000, 40 }, { 0xAAAA, 68 }, { 0xFFFE, 40 }, { 0xFFFF, 40 },
  };
  char msg[64];
  for (unsigned i = 0; i < sizeof sweep / sizeof sweep[0]; i++) {
    unsigned cycles = 38 + m68k_muls_extra_cycles((uint16_t)sweep[i][0]);
    snprintf(msg, sizeof msg, "muls %04X = %u, expected %u", sweep[i][0], cycles, sweep[i][1]);
    REQUIRE(cycles == sweep[i][1], msg);
  }
  return 0;
}

static int test_trace_mode(void)
{
  cur_name = "trace-mode-traps";
  const char *err = "build/tests/trace_mode.txt";
  remove(err);
  fflush(NULL);
  pid_t pid = fork();
  REQUIRE(pid >= 0, "fork failed");
  if (pid == 0) {
    if (!freopen(err, "w", stderr)) _exit(4);
    struct cpu *c = &g_cpu;
    clear_cpu(c);
    c->cycle_end = (int64_t)1 << 60;
    TEST_INSN(0x001234u, 28);
    m68k_set_sr(c, 0xA000);
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child exit status");
  char line[256];
  FILE *f = fopen(err, "r");
  REQUIRE(f != NULL, "stderr file missing");
  size_t n = fread(line, 1, sizeof line - 1, f);
  fclose(f);
  line[n] = 0;
  char why[320];
  snprintf(why, sizeof why, "trap does not name trace mode: %s", line);
  REQUIRE(strcmp(line, "TRAP pc=001234: trace mode\n") == 0, why);
  return 0;
}

static int test_sr_trap_pc(void)
{
  cur_name = "sr-trap-pc";
  const char *err = "build/tests/sr_trap_pc.txt";
  remove(err);
  fflush(NULL);
  pid_t pid = fork();
  REQUIRE(pid >= 0, "fork failed");
  if (pid == 0) {
    if (!freopen(err, "w", stderr)) _exit(4);
    struct cpu *c = &g_cpu;
    clear_cpu(c);
    c->cycle_end = (int64_t)1 << 60;
    c->jump_from = 0x0000AA;
    TEST_INSN(0x001234u, 28);
    m68k_set_sr(c, 0x0000);
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child exit status");
  char line[256];
  FILE *f = fopen(err, "r");
  REQUIRE(f != NULL, "stderr file missing");
  size_t n = fread(line, 1, sizeof line - 1, f);
  fclose(f);
  line[n] = 0;
  char why[320];
  snprintf(why, sizeof why, "trap does not name the SR-writing instruction: %s",
           line);
  REQUIRE(strcmp(line, "TRAP pc=001234: left supervisor mode\n") == 0, why);
  return 0;
}

static int test_jump(void)
{
  cur_name = "jump-mask";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  handler_expect = 0;
  handler_runs = 0;
  other_runs = 0;
  wr16(0xFFFFFE00, 0x2000);
  wr32(0xFFFFFE02, 0x00003456);
  c->a[7] = 0xFFFFFE00;
  c->pc = 0xFF004284;
  m68k_jump(c);
  REQUIRE(handler_runs == 1, "handler not reached");
  REQUIRE(other_runs == 0, "wrong function called");
  REQUIRE(c->pc == 0x3456, "pc not restored");
  REQUIRE(c->a[7] == 0xFFFFFE06, "a7 wrong");
  return 0;
}

static int test_unknown(void)
{
  cur_name = "unknown-target";
  const char *path = "build/tests/unknown_test.txt";
  remove(path);
  fflush(NULL);
  pid_t pid = fork();
  REQUIRE(pid >= 0, "fork failed");
  if (pid == 0) {
    setenv("RISTAR_UNKNOWN_LOG", path, 1);
    memset(&g_cpu, 0, sizeof g_cpu);
    g_cpu.pc = 0x00ABCDEE;
    g_cpu.jump_from = 0x1000;
    g_cpu.jump_kind = 'j';
    m68k_jump(&g_cpu);
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child exit status");
  char line[256];
  FILE *f = fopen(path, "r");
  REQUIRE(f != NULL, "log file missing");
  size_t n = fread(line, 1, sizeof line - 1, f);
  fclose(f);
  line[n] = 0;
  REQUIRE(strcmp(line, "j 001000 abcdee\n") == 0, "log contents");
  return 0;
}

static void feed_steps(struct trace *t, int n, int perturb_at, uint32_t perturb)
{
  for (int i = 0; i < n; i++) {
    uint32_t d[8], a[8];
    for (int j = 0; j < 8; j++) {
      d[j] = (uint32_t)i + (uint32_t)j;
      a[j] = (uint32_t)i * 3u + (uint32_t)j;
    }
    if (i == perturb_at) d[0] = perturb;
    trace_step(t, 0x1000 + 2u * (uint32_t)i, d, a, (uint16_t)(0x2000 | (i & 0x1F)));
  }
}

static int read_lines(const char *path, char *first, char *last, int *count)
{
  FILE *f = fopen(path, "r");
  if (!f) return 0;
  char line[512];
  *count = 0;
  first[0] = 0;
  last[0] = 0;
  while (fgets(line, sizeof line, f)) {
    if (*count == 0) snprintf(first, 512, "%s", line);
    snprintf(last, 512, "%s", line);
    (*count)++;
  }
  fclose(f);
  return 1;
}

static int test_resume(void)
{
  cur_name = "resume";
  struct cpu *c = &g_cpu;
  clear_cpu(c);
  rts_runs = 0;
  c->a[7] = 0xFFFFF000;
  wr32(c->a[7], 0x00001111);
  c->pc = 0x002000;
  REQUIRE(m68k_resume(c) == 1, "resume refused a known entry");
  REQUIRE(rts_runs == 1, "resume did not call the function");
  REQUIRE(c->pc == 0x00001111, "resume did not run to the return address");
  REQUIRE(c->a[7] == 0xFFFFF004, "resume did not pop the return address");

  c->pc = 0x002222;
  REQUIRE(m68k_resume(c) == 0, "resume accepted an unknown address");
  REQUIRE(c->pc == 0x002222, "resume changed pc for an unknown address");
  REQUIRE(rts_runs == 1, "resume called a function for an unknown address");
  return 0;
}

static int test_run_unknown(void)
{
  cur_name = "run-unknown";
  const char *log = "build/tests/run_unknown_log.txt";
  const char *err = "build/tests/run_unknown_err.txt";
  remove(log);
  remove(err);
  fflush(NULL);
  pid_t pid = fork();
  REQUIRE(pid >= 0, "fork failed");
  if (pid == 0) {
    setenv("RISTAR_UNKNOWN_LOG", log, 1);
    if (!freopen(err, "w", stderr)) _exit(4);
    memset(&g_cpu, 0, sizeof g_cpu);
    g_cpu.pc = 0x00ABCDEE;
    m68k_run(&g_cpu);
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child exit status");
  char line[256];
  FILE *f = fopen(log, "r");
  REQUIRE(f != NULL, "log file missing");
  size_t n = fread(line, 1, sizeof line - 1, f);
  fclose(f);
  line[n] = 0;
  REQUIRE(strcmp(line, "r 000000 abcdee\n") == 0, "log contents");
  f = fopen(err, "r");
  REQUIRE(f != NULL, "stderr file missing");
  n = fread(line, 1, sizeof line - 1, f);
  fclose(f);
  line[n] = 0;
  REQUIRE(strstr(line, "UNKNOWN TARGET ABCDEE") != NULL, "stderr message");
  return 0;
}

static int test_unknown_log_opt_in(void)
{
  cur_name = "unknown-log-opt-in";
  const char *dir = "build/tests/g9";
  const char *err = "build/tests/g9_err.txt";
  const char *log = "build/tests/g9/build/run/unknown_targets.txt";
  mkdir("build/tests", 0777);
  mkdir(dir, 0777);
  mkdir("build/tests/g9/build", 0777);
  mkdir("build/tests/g9/build/run", 0777);
  remove(log);
  remove(err);
  fflush(NULL);
  pid_t pid = fork();
  REQUIRE(pid >= 0, "fork failed");
  if (pid == 0) {
    if (!freopen(err, "w", stderr)) _exit(4);
    unsetenv("RISTAR_UNKNOWN_LOG");
    if (chdir(dir) != 0) _exit(4);
    memset(&g_cpu, 0, sizeof g_cpu);
    g_cpu.pc = 0x00ABCDEE;
    m68k_jump(&g_cpu);
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child exit status");
  REQUIRE(access(log, F_OK) != 0,
          "trap_unknown wrote a log without an explicit path");
  return 0;
}

static int test_trace(void)
{
  cur_name = "trace";
  struct trace t1, t2, t3;
  trace_init(&t1);
  trace_init(&t2);
  trace_init(&t3);
  feed_steps(&t1, 70000, -1, 0);
  feed_steps(&t2, 70000, -1, 0);
  feed_steps(&t3, 70000, 12345, 0xDEADBEEF);
  REQUIRE(t1.index == 70000, "index");
  REQUIRE(t1.hash == t2.hash, "same steps hashed differently");
  REQUIRE(t1.hash != t3.hash, "perturbed step did not change hash");

  char first[512], last[512];
  int count = 0;

  struct trace th;
  trace_init(&th);
  th.hash_file = fopen("build/tests/trace_hash_test.txt", "w");
  REQUIRE(th.hash_file != NULL, "cannot open hash file");
  feed_steps(&th, 70000, -1, 0);
  trace_close(&th);
  REQUIRE(read_lines("build/tests/trace_hash_test.txt", first, last, &count), "cannot read hash file");
  REQUIRE(count == 2, "hash file line count");
  REQUIRE(strncmp(first, "0 ", 2) == 0, "chunk line");
  REQUIRE(strncmp(last, "end 70000 ", 10) == 0, "end line");

  struct trace td;
  trace_init(&td);
  td.dump_file = fopen("build/tests/trace_dump_test.txt", "w");
  REQUIRE(td.dump_file != NULL, "cannot open dump file");
  td.dump_from = 5;
  td.dump_count = 3;
  feed_steps(&td, 70000, -1, 0);
  trace_close(&td);
  REQUIRE(read_lines("build/tests/trace_dump_test.txt", first, last, &count), "cannot read dump file");
  REQUIRE(count == 3, "dump line count");
  REQUIRE(strncmp(first, "5 00100A ", 9) == 0, "dump first line");
  return 0;
}

int main(void)
{
  struct test { const char *name; int (*fn)(void); };
  struct test tests[] = {
    { "rom-read", test_rom },
    { "ram", test_ram },
    { "io-dispatch", test_io },
    { "reset", test_reset },
    { "sr", test_sr },
    { "interrupt-entry", test_irq_entry },
    { "sync", test_sync },
    { "deferred-charge", test_deferred_charge },
    { "sync-boundary", test_sync_boundary },
    { "irq-charge", test_irq_charge },
    { "irq-return-reports-continue", test_irq_returns_continue },
    { "irq-rewritten-pc-reports-unwound", test_irq_rewritten_pc_reports_unwound },
    { "irq-pea-rts-not-unwound", test_irq_pea_rts_not_unwound },
    { "irq-in-insn-unwound", test_irq_in_insn_unwound },
    { "insn-returns-before-interrupted-insn", test_insn_returns_before_interrupted_insn },
    { "irq-resync-after-handler", test_irq_resync_after_handler },
    { "irq-no-sync-before-first-handler-insn", test_irq_no_sync_before_first_handler_insn },
    { "irq-far-event-keeps-cycle-end", test_irq_far_event_keeps_cycle_end },
    { "irq-entry-phase", test_irq_entry_phase },
    { "irq-entry-phase-in-sr-write", test_irq_entry_phase_in_sr_write },
    { "irq-before-refresh", test_irq_before_refresh },
    { "refresh-charge", test_refresh_charge },
    { "refresh-skip", test_refresh_skip },
    { "divide-cycles", test_divide_cycles },
    { "muls-cycles", test_muls_cycles },
    { "trace-mode-traps", test_trace_mode },
    { "sr-trap-pc", test_sr_trap_pc },
    { "jump-mask", test_jump },
    { "unknown-target", test_unknown },
    { "resume", test_resume },
    { "run-unknown", test_run_unknown },
    { "unknown-log-opt-in", test_unknown_log_opt_in },
    { "trace", test_trace },
  };
  for (unsigned i = 0; i < sizeof tests / sizeof tests[0]; i++) {
    if (tests[i].fn() == 0) printf("ok %s\n", tests[i].name);
    else failures++;
  }
  if (failures) {
    printf("FAIL: check-platform-core %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-platform-core\n");
  return 0;
}
