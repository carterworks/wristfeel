#include "m68k.h"
#include "bus.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

void ram_FFEA70(struct cpu *c);

const uint8_t m68k_opcode_cycles[65536] = { [0x4EF9] = 12 };

static const char *cur_name;
static int failures;

#define REQUIRE(cond, msg) do { \
  if (!(cond)) { printf("NOT OK %s: %s\n", cur_name, msg); return 1; } \
} while (0)

uint8_t io_read8(uint32_t addr)
{
  (void)addr;
  return 0xFF;
}

uint16_t io_read16(uint32_t addr)
{
  (void)addr;
  return 0xFFFF;
}

void io_write8(uint32_t addr, uint8_t value)
{
  (void)addr;
  (void)value;
}

void io_write16(uint32_t addr, uint16_t value)
{
  (void)addr;
  (void)value;
}

void hw_sync(struct cpu *c)
{
  (void)c;
}

void hw_irq_ack(struct cpu *c, int level)
{
  (void)c;
  (void)level;
}

static int handler_a_runs;
static int handler_b_runs;

static void f_handler_a(struct cpu *c)
{
  (void)c;
  handler_a_runs++;
}

static void f_handler_b(struct cpu *c)
{
  (void)c;
  handler_b_runs++;
}

const struct m68k_func m68k_functab[] = {
  { 0x001000, f_handler_a },
  { 0x002000, f_handler_b },
};
const unsigned m68k_functab_len = sizeof m68k_functab / sizeof m68k_functab[0];

static void prepare(uint32_t target)
{
  memset(&g_cpu, 0, sizeof g_cpu);
  memset(ram, 0, sizeof ram);
  wr16(0xFFEA70, 0x4EF9);
  wr32(0xFFEA72, target);
  g_cpu.a[7] = 0xFFFFFE00;
  g_cpu.cycle_end = 1 << 30;
  handler_a_runs = 0;
  handler_b_runs = 0;
}

static int test_dispatch_stored(void)
{
  cur_name = "dispatch-stored-target";
  prepare(0x001000);
  ram_FFEA70(&g_cpu);
  REQUIRE(handler_a_runs == 1 && handler_b_runs == 0, "wrong handler ran");
  REQUIRE(g_cpu.pc == 0x001000, "pc is not the stored target");
  return 0;
}

static int test_dispatch_other(void)
{
  cur_name = "dispatch-other-target";
  prepare(0x002000);
  ram_FFEA70(&g_cpu);
  REQUIRE(handler_b_runs == 1 && handler_a_runs == 0, "wrong handler ran");
  REQUIRE(g_cpu.pc == 0x002000, "pc is not the stored target");
  return 0;
}

static int test_cost(void)
{
  cur_name = "cost-once";
  prepare(0x001000);
  g_cpu.cycles = 100;
  ram_FFEA70(&g_cpu);
  REQUIRE(g_cpu.cycles == 100, "cost charged before the next instruction starts");
  REQUIRE(g_cpu.pending == m68k_opcode_cycles[0x4EF9] * 7, "cost not charged once");
  REQUIRE(g_cpu.cycles + g_cpu.pending == 100 + m68k_opcode_cycles[0x4EF9] * 7,
          "total cost");
  return 0;
}

static int run_child(void (*fn)(void))
{
  fflush(NULL);
  pid_t pid = fork();
  if (pid < 0) return -1;
  if (pid == 0) {
    fn();
    _exit(0);
  }
  int status = 0;
  waitpid(pid, &status, 0);
  return status;
}

static int read_file(const char *path, char *buffer, size_t size)
{
  FILE *f = fopen(path, "r");
  if (!f) return 0;
  size_t n = fread(buffer, 1, size - 1, f);
  fclose(f);
  buffer[n] = 0;
  return 1;
}

static const char *trap_path = "build/tests/ram_trampoline_trap.txt";

static void child_bad_opcode(void)
{
  if (!freopen(trap_path, "w", stderr)) _exit(4);
  prepare(0x001000);
  wr16(0xFFEA70, 0x1234);
  ram_FFEA70(&g_cpu);
  _exit(0);
}

static int test_bad_opcode(void)
{
  cur_name = "bad-opcode-traps";
  remove(trap_path);
  int status = run_child(child_bad_opcode);
  REQUIRE(status != -1, "fork failed");
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child did not exit 3");
  char text[512];
  REQUIRE(read_file(trap_path, text, sizeof text), "trap message missing");
  char want[128];
  snprintf(want, sizeof want, "TRAP pc=%06X: %s\n", 0xFFEA70,
           "H-int trampoline is not a jmp abs.l");
  REQUIRE(strcmp(text, want) == 0, "wrong trap message");
  return 0;
}

static const char *unknown_path = "build/tests/ram_trampoline_unknown.txt";
static const char *unknown_log_path = "build/tests/ram_trampoline_unknown_log.txt";

static void child_unknown_target(void)
{
  if (!freopen(unknown_path, "w", stderr)) _exit(4);
  setenv("RISTAR_UNKNOWN_LOG", unknown_log_path, 1);
  prepare(0x00ABCDEE);
  ram_FFEA70(&g_cpu);
  _exit(0);
}

static int test_unknown_target(void)
{
  cur_name = "unknown-target-traps";
  remove(unknown_path);
  remove(unknown_log_path);
  int status = run_child(child_unknown_target);
  REQUIRE(status != -1, "fork failed");
  REQUIRE(WIFEXITED(status) && WEXITSTATUS(status) == 3, "child did not exit 3");
  char text[512];
  REQUIRE(read_file(unknown_path, text, sizeof text), "trap message missing");
  char want[128];
  snprintf(want, sizeof want, "UNKNOWN TARGET %06X from %06X kind %c\n",
           0x00ABCDEE, 0xFFEA70, 'j');
  REQUIRE(strcmp(text, want) == 0, "wrong unknown-target message");
  return 0;
}

int main(void)
{
  struct test { const char *name; int (*fn)(void); };
  struct test tests[] = {
    { "dispatch-stored-target", test_dispatch_stored },
    { "dispatch-other-target", test_dispatch_other },
    { "cost-once", test_cost },
    { "bad-opcode-traps", test_bad_opcode },
    { "unknown-target-traps", test_unknown_target },
  };
  for (unsigned i = 0; i < sizeof tests / sizeof tests[0]; i++) {
    if (tests[i].fn() == 0) printf("ok %s\n", tests[i].name);
    else failures++;
  }
  if (failures) {
    printf("FAIL: check-ram-trampoline %d failed\n", failures);
    return 1;
  }
  printf("PASS: check-ram-trampoline\n");
  return 0;
}
