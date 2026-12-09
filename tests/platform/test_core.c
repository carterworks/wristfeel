#include "m68k.h"
#include "bus.h"
#include "trace.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static const char *cur_name;
static int failures;

#define REQUIRE(cond, msg) do { \
  if (!(cond)) { printf("NOT OK %s: %s\n", cur_name, msg); return 1; } \
} while (0)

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
static int hw_sync_irq;
static int64_t hw_sync_cycles;
static int ack_calls;
static int ack_level;

void hw_sync(struct cpu *c)
{
  hw_sync_calls++;
  hw_sync_cycles = c->cycles;
  if (hw_sync_irq) {
    c->irq = (uint8_t)hw_sync_irq;
    hw_sync_irq = 0;
  }
}

void hw_irq_ack(struct cpu *c, int level)
{
  ack_calls++;
  ack_level = level;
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
              && c->cycles == 1308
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

const struct m68k_func m68k_functab[] = {
  { 0x001000, f_other },
  { 0x001100, f_irq_seq },
  { 0x002000, f_rts },
  { 0x004284, f_handler },
  { 0x004300, f_other },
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
  memset(c, 0, sizeof *c);
  c->d[0] = 0xFFFFFFFFu;
  m68k_reset(c);
  REQUIRE(m68k_get_sr(c) == 0x2704, "reset SR");
  REQUIRE(c->d[0] == 0xFFFFFFFFu, "reset touched a data register");
  return 0;
}

static int test_sr(void)
{
  cur_name = "sr";
  struct cpu *c = &g_cpu;
  memset(c, 0, sizeof *c);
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
  memset(c, 0, sizeof *c);
  rom[0x78] = 0x00;
  rom[0x79] = 0x00;
  rom[0x7A] = 0x42;
  rom[0x7B] = 0x84;
  handler_runs = 0;
  handler_expect = 1;
  handler_ok = 0;
  ack_calls = 0;
  ack_level = -1;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2315);
  c->irq = 6;
  c->cycles = 1000;
  c->cycle_end = 1000;
  m68k_irq(c, 0x00001234);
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
  memset(c, 0, sizeof *c);
  handler_expect = 0;
  handler_runs = 0;
  hw_sync_calls = 0;
  hw_sync_irq = 0;
  ack_calls = 0;
  ack_level = -1;
  m68k_set_sr(c, 0x2303);
  c->a[7] = 0xFFFFFE00;
  c->irq = 0;
  m68k_sync(c, 0x00002000);
  REQUIRE(hw_sync_calls == 1, "hw_sync not called once");
  REQUIRE(handler_runs == 0, "handler ran without irq");

  hw_sync_calls = 0;
  handler_runs = 0;
  hw_sync_irq = 6;
  c->a[7] = 0xFFFFFE00;
  m68k_set_sr(c, 0x2303);
  m68k_sync(c, 0x00002000);
  REQUIRE(hw_sync_calls == 1, "hw_sync not called once with irq");
  REQUIRE(handler_runs == 1, "handler did not run exactly once");
  REQUIRE(c->pc == 0x2000, "pc not restored");
  hw_sync_irq = 0;
  return 0;
}

static int test_deferred_charge(void)
{
  cur_name = "deferred-charge";
  struct cpu *c = &g_cpu;
  memset(c, 0, sizeof *c);
  c->cycle_end = (int64_t)1 << 60;
  INSN(0x001000u, 28);
  INSN(0x001002u, 56);
  io_reset();
  (void)rd16(0xC00004);
  REQUIRE(io_n == 1, "hardware access count");
  REQUIRE(io_cycles[0] == 28, "hardware saw the instruction end time");
  REQUIRE(c->cycles == 28 && c->pending == 56, "cycle split");
  REQUIRE(c->cycles + c->pending == 84, "total after two instructions");
  INSN(0x001004u, 0);
  REQUIRE(c->cycles == 84 && c->pending == 0, "third instruction charged the second");
  return 0;
}

static int test_sync_boundary(void)
{
  cur_name = "sync-boundary";
  struct cpu *c = &g_cpu;
  memset(c, 0, sizeof *c);
  hw_sync_calls = 0;
  hw_sync_irq = 0;
  hw_sync_cycles = -1;
  c->cycle_end = 70;
  INSN(0x002000u, 70);
  REQUIRE(hw_sync_calls == 0, "sync before the deadline");
  INSN(0x002002u, 70);
  REQUIRE(hw_sync_calls == 1, "no sync at the instruction that reaches the deadline");
  REQUIRE(hw_sync_cycles == 70, "sync did not see the previous instruction charged");
  return 0;
}

static int test_irq_charge(void)
{
  cur_name = "irq-charge";
  struct cpu *c = &g_cpu;
  memset(c, 0, sizeof *c);
  rom[0x70] = 0x00;
  rom[0x71] = 0x00;
  rom[0x72] = 0x11;
  rom[0x73] = 0x00;
  hw_sync_calls = 0;
  hw_sync_irq = 4;
  ack_calls = 0;
  ack_level = -1;
  irq_seq_runs = 0;
  irq_seq_seen = -1;
  c->s = 1;
  c->imask = 0;
  c->a[7] = 0xFFFFFE00;
  c->cycle_end = 70;
  INSN(0x002200u, 70);
  INSN(0x002202u, 70);
  REQUIRE(irq_seq_runs == 1, "handler did not run");
  REQUIRE(irq_seq_seen == 378, "handler start time");
  REQUIRE(c->cycles == 546, "interrupt sequence charge");
  REQUIRE(c->pending == 70, "interrupted instruction cost");
  REQUIRE(c->cycles + c->pending == 616, "total charge");
  REQUIRE(c->pc == 0x002202, "rte return pc");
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
    memset(c, 0, sizeof *c);
    c->cycle_end = (int64_t)1 << 60;
    c->jump_from = 0x0000AA;
    INSN(0x001234u, 28);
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
  memset(c, 0, sizeof *c);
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
  memset(c, 0, sizeof *c);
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
    { "sr-trap-pc", test_sr_trap_pc },
    { "jump-mask", test_jump },
    { "unknown-target", test_unknown },
    { "resume", test_resume },
    { "run-unknown", test_run_unknown },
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
