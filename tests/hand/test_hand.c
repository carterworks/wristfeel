#include "hand_cases.h"
#include "m68k_hand.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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
  (void)level;
  c->irq = 0;
}

#define CALL_STACK 0x00FFF000u

static void drop_to_3000(struct cpu *c)
{
  c->a[7] += 4;
  c->pc = 0x00003000u;
}

static void drop_to_unknown(struct cpu *c)
{
  c->a[7] += 4;
  c->pc = 0x00DEAD00u;
}

static void rts_to_ret(struct cpu *c)
{
  m68k_rts(c);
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

static int call_status_checks(void)
{
  int failures = 0;
  struct cpu *c = &g_cpu;

  memset(c, 0, sizeof *c);
  c->a[7] = CALL_STACK - 4u;
  wr32(CALL_STACK - 4u, 0x001002u);
  wr32(CALL_STACK, 0x001002u);
  int status = m68k_call(c, drop_to_3000, 0x001002u);
  if (status != 0 || c->pc != 0x00003000u || c->a[7] != CALL_STACK - 4u
      || c->d[1] != 0) {
    printf("not ok call-dead status=%d pc=%06X a7=%08X d1=%08X\n",
           status, c->pc, c->a[7], c->d[1]);
    failures++;
  } else {
    printf("ok call-dead\n");
  }

  memset(c, 0, sizeof *c);
  c->a[7] = CALL_STACK - 4u;
  wr32(CALL_STACK - 4u, 0x001002u);
  wr32(CALL_STACK, 0x001002u);
  status = m68k_call(c, drop_to_unknown, 0x001002u);
  if (status != 0 || c->pc != 0x00DEAD00u || c->a[7] != CALL_STACK - 4u) {
    printf("not ok call-unknown status=%d pc=%06X a7=%08X\n",
           status, c->pc, c->a[7]);
    failures++;
  } else {
    printf("ok call-unknown\n");
  }

  memset(c, 0, sizeof *c);
  c->a[7] = CALL_STACK - 4u;
  wr32(CALL_STACK - 4u, 0x001002u);
  status = m68k_call(c, rts_to_ret, 0x001002u);
  if (status != 1 || c->pc != 0x001002u || c->a[7] != CALL_STACK - 4u) {
    printf("not ok call-normal status=%d pc=%06X a7=%08X\n",
           status, c->pc, c->a[7]);
    failures++;
  } else {
    printf("ok call-normal\n");
  }
  return failures;
}

static int sync_marker;

static void probe_sync_unwind(struct cpu *c)
{
  SYNC(0x002000);
  sync_marker = 1;
}

static int sync_unwind_check(void)
{
  struct cpu *c = &g_cpu;
  memset(c, 0, sizeof *c);
  memset(ram, 0, sizeof ram);
  write_vector(6, 0x00001F00u);
  c->a[7] = CALL_STACK;
  c->s = 1;
  c->imask = 0;
  c->irq = 6;
  c->cycles = 1000;
  c->cycle_end = 1000;
  c->pending = 0;
  sync_marker = 0;
  probe_sync_unwind(c);
  if (sync_marker != 0 || c->pc != 0x00001F20u || c->a[7] != CALL_STACK) {
    printf("not ok sync-unwind marker=%d pc=%06X a7=%08X\n",
           sync_marker, c->pc, c->a[7]);
    return 1;
  }
  printf("ok sync-unwind\n");
  return 0;
}

enum { RANDOM_STATES = 2000 };


static uint64_t rng_state;

static uint32_t rnd32(void)
{
  uint64_t z = (rng_state += 0x9E3779B97F4A7C15ULL);
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
  z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
  return (uint32_t)((z ^ (z >> 31)) >> 32);
}

static void random_state(struct cpu *c)
{
  memset(c, 0, sizeof *c);
  for (int i = 0; i < 8; i++) c->d[i] = rnd32();
  for (int i = 0; i < 8; i++) c->a[i] = rnd32();
  c->a[7] = 0x00E10000u | (rnd32() & 0x001EFFFCu);
  c->pc = rnd32() & 0xFFFFFFu;
  c->usp = rnd32();
  c->x = (uint8_t)(rnd32() & 1u);
  c->n = (uint8_t)(rnd32() & 1u);
  c->z = (uint8_t)(rnd32() & 1u);
  c->v = (uint8_t)(rnd32() & 1u);
  c->c = (uint8_t)(rnd32() & 1u);
  c->imask = (uint8_t)(rnd32() & 7u);
  c->s = 1;
  c->irq = 0;
  c->cycles = (int64_t)(rnd32() & 0x000FFFFFu);
  c->cycle_end = c->cycles + (int64_t)(rnd32() % 8192u) - 4096;
  c->pending = (int64_t)(rnd32() % 8192u) - 4096;
  c->insn_pc = rnd32();
  c->jump_from = rnd32();
  c->jump_kind = (uint8_t)"jcrv"[rnd32() & 3u];
}

static void random_memory(void)
{
  for (uint32_t offset = 0; offset < 0x10000u; offset += 4u) {
    uint32_t value = rnd32();
    ram[offset] = (uint8_t)(value >> 24);
    ram[offset + 1] = (uint8_t)(value >> 16);
    ram[offset + 2] = (uint8_t)(value >> 8);
    ram[offset + 3] = (uint8_t)value;
  }
}

static void random_stack(struct cpu *c)
{
  uint32_t base = c->a[7] - 0x400u;
  for (uint32_t offset = 0; offset < 0x800u; offset += 4u) {
    uint32_t value = rnd32();
    uint32_t address = base + offset;
    ram[address & 0xFFFF] = (uint8_t)(value >> 24);
    ram[(address + 1) & 0xFFFF] = (uint8_t)(value >> 16);
    ram[(address + 2) & 0xFFFF] = (uint8_t)(value >> 8);
    ram[(address + 3) & 0xFFFF] = (uint8_t)value;
  }
}

static uint8_t memory_start[0x10000];
static uint8_t memory_translated[0x10000];

static int cpu_difference(const struct cpu *translated, const struct cpu *hand,
                          char *text, size_t size)
{
#define DIFF32(name, left, right) do { \
  uint32_t a = (left); \
  uint32_t b = (right); \
  if (a != b) { \
    snprintf(text, size, "%s translated=%08X hand=%08X", name, a, b); \
    return 1; \
  } \
} while (0)
#define DIFF8(name, left, right) do { \
  uint8_t a = (uint8_t)(left); \
  uint8_t b = (uint8_t)(right); \
  if (a != b) { \
    snprintf(text, size, "%s translated=%02X hand=%02X", name, a, b); \
    return 1; \
  } \
} while (0)
#define DIFF64(name, left, right) do { \
  int64_t a = (left); \
  int64_t b = (right); \
  if (a != b) { \
    snprintf(text, size, "%s translated=%lld hand=%lld", name, \
             (long long)a, (long long)b); \
    return 1; \
  } \
} while (0)

  for (int i = 0; i < 8; i++) {
    char name[8];
    snprintf(name, sizeof name, "d%d", i);
    DIFF32(name, translated->d[i], hand->d[i]);
  }
  for (int i = 0; i < 8; i++) {
    char name[8];
    snprintf(name, sizeof name, "a%d", i);
    DIFF32(name, translated->a[i], hand->a[i]);
  }
  DIFF32("pc", translated->pc, hand->pc);
  DIFF32("usp", translated->usp, hand->usp);
  DIFF8("x", translated->x, hand->x);
  DIFF8("n", translated->n, hand->n);
  DIFF8("z", translated->z, hand->z);
  DIFF8("v", translated->v, hand->v);
  DIFF8("c", translated->c, hand->c);
  DIFF8("imask", translated->imask, hand->imask);
  DIFF8("s", translated->s, hand->s);
  DIFF8("irq", translated->irq, hand->irq);
  DIFF64("cycles", translated->cycles, hand->cycles);
  DIFF64("cycle_end", translated->cycle_end, hand->cycle_end);
  DIFF64("pending", translated->pending, hand->pending);
  DIFF32("insn_pc", translated->insn_pc, hand->insn_pc);
  DIFF32("jump_from", translated->jump_from, hand->jump_from);
  DIFF8("jump_kind", translated->jump_kind, hand->jump_kind);
  return 0;

#undef DIFF32
#undef DIFF8
#undef DIFF64
}

static int memory_difference(char *text, size_t size)
{
  for (uint32_t offset = 0; offset < 0x10000u; offset++) {
    if (ram[offset] != memory_translated[offset]) {
      snprintf(text, size, "memory offset=%04X translated=%02X hand=%02X",
               offset, memory_translated[offset], ram[offset]);
      return 1;
    }
  }
  return 0;
}

static const struct hand_case *find_case(const char *name)
{
  for (unsigned i = 0; i < hand_cases_count; i++) {
    if (strcmp(hand_cases[i].name, name) == 0) return &hand_cases[i];
  }
  return NULL;
}

static int run_trap(const char *name, const char *mode)
{
  const struct hand_case *found = find_case(name);
  if (found == NULL) {
    fprintf(stderr, "unknown case %s\n", name);
    return 2;
  }
  memset(&g_cpu, 0, sizeof g_cpu);
  memset(ram, 0, sizeof ram);
  g_cpu.a[7] = 0x00FFF000u;
  g_cpu.a[0] = 0x00DEAD00u;
  g_cpu.s = 1;
  g_cpu.imask = 7;
  g_cpu.cycle_end = (int64_t)1 << 60;
  if (strcmp(mode, "translated") == 0) found->translated(&g_cpu);
  else if (strcmp(mode, "hand") == 0) found->hand(&g_cpu);
  else {
    fprintf(stderr, "unknown mode %s\n", mode);
    return 2;
  }
  fprintf(stderr, "case %s did not trap\n", name);
  return 7;
}

int main(int argc, char **argv)
{
  if (argc == 4 && strcmp(argv[1], "--trap") == 0)
    return run_trap(argv[2], argv[3]);
  if (argc != 3 || strcmp(argv[1], "--seed") != 0) {
    fprintf(stderr, "usage: %s --seed N | --trap CASE translated|hand\n", argv[0]);
    return 2;
  }
  char *end = NULL;
  unsigned long long seed = strtoull(argv[2], &end, 10);
  if (end == argv[2] || *end != '\0') {
    fprintf(stderr, "invalid seed %s\n", argv[2]);
    return 2;
  }
  printf("seed %llu\n", seed);
  printf("states-per-case %d\n", RANDOM_STATES);
  rng_state = seed;
  int failures = 0;
  failures += call_status_checks();
  failures += sync_unwind_check();
  for (unsigned index = 0; index < hand_cases_count; index++) {
    const struct hand_case *item = &hand_cases[index];
    unsigned long long case_seed = (unsigned long long)rng_state;
    int difference = 0;
    int reported = 0;
    random_memory();
    for (int state = 0; state < RANDOM_STATES; state++) {
      random_state(&g_cpu);
      random_stack(&g_cpu);
      if (item->setup != NULL) item->setup(&g_cpu);
      struct cpu start = g_cpu;
      memcpy(memory_start, ram, sizeof ram);
      item->translated(&g_cpu);
      struct cpu translated = g_cpu;
      memcpy(memory_translated, ram, sizeof ram);
      g_cpu = start;
      memcpy(ram, memory_start, sizeof ram);
      item->hand(&g_cpu);
      struct cpu hand = g_cpu;
      char detail[160];
      int differs = cpu_difference(&translated, &hand, detail, sizeof detail);
      if (!differs) differs = memory_difference(detail, sizeof detail);
      if (differs) {
        difference = 1;
        if (item->detect) {
          if (!reported) {
            printf("ok detects-%s state=%d %s\n", item->name + 8, state, detail);
            reported = 1;
          }
        } else {
          printf("not ok %s state=%d %s\n", item->name, state, detail);
          break;
        }
      }
    }
    if (item->detect) {
      if (!difference) {
        printf("not ok detects-%s: no difference in %d states (seed %llu)\n",
               item->name + 8, RANDOM_STATES, case_seed);
        failures++;
      } else {
        printf("ok detects-%s states=%d\n", item->name + 8, RANDOM_STATES);
      }
    } else if (difference) {
      failures++;
    } else {
      printf("ok %s states=%d\n", item->name, RANDOM_STATES);
    }
  }
  if (failures) {
    printf("FAIL: hand-helpers %d case(s) failed\n", failures);
    return 1;
  }
  printf("PASS: hand-helpers\n");
  return 0;
}
