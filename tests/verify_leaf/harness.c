#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <setjmp.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "m68k.h"
#include "bus.h"

#include "case_data.h"

#define SYNC_CAP (1u << 20)
#define INSN_BUDGET 4000000
#define LUMP_LIMIT 1120
#define MAX_ATTEMPT_FACTOR 8
#define DIRECTED_ATTEMPT_FACTOR 8
#define READ_LOG_CAP 4096
#define MAX_REPAIRS 8
#define MUTATION_ROUNDS 3
#define PARENTS_PER_EDGE 8
#define FOCUS_ATTEMPT_FACTOR 64
#define INTERRUPT_FRAME_BYTES 32
#define STATE_ALARM_SECONDS 3
#define CANDIDATE_BLOCK_BUDGET 4000000

enum {
  JMP_FAULT = 1,
  JMP_TRAP,
  JMP_BUDGET,
  JMP_LEFT,
  JMP_CAPTURE,
  JMP_ALARM,
};

enum {
  FAULT_NONE = 0,
  FAULT_ODD,
  FAULT_ROM_WRITE,
  FAULT_OUTSIDE,
};

enum {
  INVALID_NONE = 0,
  INVALID_FAULT,
  INVALID_TRAP,
  INVALID_BUDGET,
  INVALID_LEFT,
  INVALID_OTHER,
  INVALID_TIMEOUT,
  INVALID_PERTURBED_FAULT,
  INVALID_REASONS,
};

enum {
  FAIL_NONE = 0,
  FAIL_SYNC_PC,
  FAIL_EXTRA_SYNC,
  FAIL_MISSING_SYNC,
  FAIL_REGISTER,
  FAIL_FLAG,
  FAIL_TIME,
  FAIL_RAM,
  FAIL_CPU,
  FAIL_LUMP,
  FAIL_CANDIDATE_FAULT,
  FAIL_CANDIDATE_TRAP,
  FAIL_CANDIDATE_BUDGET,
  FAIL_CANDIDATE_TIMEOUT,
  FAIL_LEFT_FUNCTION,
  FAIL_EXTRA_READ,
};

enum { KIND_GENERATED = 0, KIND_DIRECTED = 1, KINDS = 2, KIND_FOCUSED = 2 };

enum {
  ADDR_MUTATED = 1,
  ADDR_REPAIRED = 2,
};

struct sync_record {
  uint32_t pc;
  struct cpu cpu;
  uint64_t ram_hash;
  uint64_t ram_hash2;
};

struct side_run {
  struct sync_record *log;
  size_t count;
  size_t capacity;
  uint8_t *insn_seen;
  uint8_t *edge_seen;
  uint32_t *loop_count;
  int64_t insns;
  int fault_kind;
  uint32_t fault_addr;
  uint32_t trap_pc;
  uint32_t left_pc;
  int budget_kind;
  int extra_read;
  uint32_t extra_read_addr;
  struct cpu final_cpu;
  uint8_t final_ram[0x10000];
};

struct failure {
  int kind;
  size_t index;
  char field[24];
  uint64_t original_value;
  uint64_t candidate_value;
  int64_t original_time;
  int64_t candidate_time;
  uint32_t ram_address;
  uint8_t original_byte;
  uint8_t candidate_byte;
  uint32_t original_pc;
  uint32_t candidate_pc;
};

struct read_entry {
  uint32_t addr;
  uint32_t value;
  uint8_t size;
};

struct cpu g_cpu;
int m68k_trace_cycles;

static struct side_run g_run[2];
static uint64_t g_salt[0x10000];
static uint64_t g_salt2[0x10000];
static uint64_t g_ram_hash;
static uint64_t g_ram_hash2;
static uint64_t g_seed;
static int g_seed_hidden;
static uint64_t g_current_token;
static sigjmp_buf g_jmp;
static int g_side;
static int g_previous_slot;
static int g_insn_budget = INSN_BUDGET;

static uint8_t *g_sync_slot;
static int *g_edge_head;
static int *g_edge_next;
static int *g_edge_loop;
static int *g_loop_head_slot;

static struct cpu g_start_cpu;
static uint8_t g_start_ram[0x10000];
static uint64_t g_start_hash;
static uint64_t g_start_hash2;
static int64_t g_candidate_blocks;

static int g_capture_active;
static int g_capture_side;
static int g_capture_index;
static uint8_t g_capture_ram[0x10000];

static int g_logging;
static int g_in_wide_read;
static struct read_entry g_reads[READ_LOG_CAP];
static int g_read_count;
static uint32_t g_read_stamp[0x10000];
static uint32_t g_probe_generation;
static uint8_t g_addr_flags[0x10000];
static uint16_t g_flagged[0x10000];
static int g_flagged_count;
static uint32_t g_probe_fault_addr;
static int g_probe_fault_kind;

static int g_perturb_active;
static uint64_t g_perturb_token;
static struct read_entry g_perturb_set[READ_LOG_CAP];
static int g_perturb_count;

static int g_state_boundary;
static int g_state_perturbed;
static int g_state_repairs;
static int g_state_mutation_rounds;

static unsigned long long g_insn_states[KINDS][CASE_INSN_COUNT];
static unsigned long long g_edge_states[KINDS][CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];
static unsigned long long g_loop_entered[KINDS][CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1];
static unsigned long long g_loop_zero[KINDS][CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1];
static unsigned long long g_loop_one[KINDS][CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1];
static unsigned long long g_loop_many[KINDS][CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1];
static int64_t g_max_lump;
static uint32_t g_max_lump_from;
static uint32_t g_max_lump_to;

static int g_invalid_reason;

static uint64_t g_edge_parent[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1][PARENTS_PER_EDGE];
static unsigned g_edge_parent_count[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];
static unsigned long long g_edge_focused[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];

static uint32_t g_original_read_serial[0x10000];
static uint32_t g_run_serial;
static uint32_t g_mark_serial[0x10000];
static uint32_t g_mark_generation;

#define DIRECTED_TAG 0xD000000000000000ull
#define FOCUS_TAG 0xE000000000000000ull

static void alarm_handler(int signal_number)
{
  (void)signal_number;
  siglongjmp(g_jmp, JMP_ALARM);
}

static uint64_t splitmix64(uint64_t value)
{
  value += 0x9E3779B97F4A7C15ull;
  value = (value ^ (value >> 30)) * 0xBF58476D1CE4E5B9ull;
  value = (value ^ (value >> 27)) * 0x94D049BB133111EBull;
  return value ^ (value >> 31);
}

static uint64_t rnd_next(uint64_t *state)
{
  *state += 0x9E3779B97F4A7C15ull;
  return splitmix64(*state);
}

static void die(const char *reason)
{
  fprintf(stderr, "harness: %s\n", reason);
  exit(2);
}

static int find_slot(uint32_t pc)
{
  int low = 0;
  int high = CASE_INSN_COUNT - 1;
  while (low <= high) {
    int middle = (low + high) / 2;
    uint32_t value = case_insns[middle];
    if (value == pc) return middle;
    if (value < pc) low = middle + 1;
    else high = middle - 1;
  }
  return -1;
}

static void ram_put(uint32_t offset, uint8_t value)
{
  uint8_t old = ram[offset];
  uint64_t delta = (uint64_t)(uint8_t)(value - old);
  g_ram_hash += g_salt[offset] * delta;
  g_ram_hash2 += g_salt2[offset] * delta;
  ram[offset] = value;
}

static void start_put(uint32_t offset, uint8_t value)
{
  offset &= 0xFFFFu;
  uint8_t old = g_start_ram[offset];
  uint64_t delta = (uint64_t)(uint8_t)(value - old);
  g_start_hash += g_salt[offset] * delta;
  g_start_hash2 += g_salt2[offset] * delta;
  g_start_ram[offset] = value;
}

static void start_put_sized(uint32_t offset, uint32_t value, unsigned size)
{
  for (unsigned index = 0; index < size; index++)
    start_put(offset + index, (uint8_t)(value >> (8u * (size - 1u - index))));
}

static void ram_put_sized(uint32_t offset, uint32_t value, unsigned size)
{
  for (unsigned index = 0; index < size; index++)
    ram_put((offset + index) & 0xFFFFu,
            (uint8_t)(value >> (8u * (size - 1u - index))));
}

static uint32_t ram_get_sized(uint32_t offset, unsigned size)
{
  uint32_t value = 0;
  for (unsigned index = 0; index < size; index++)
    value = (value << 8) | ram[(offset + index) & 0xFFFFu];
  return value;
}

static uint32_t start_get_sized(uint32_t offset, unsigned size)
{
  uint32_t value = 0;
  for (unsigned index = 0; index < size; index++)
    value = (value << 8) | g_start_ram[(offset + index) & 0xFFFFu];
  return value;
}

static void ram_hash_reset(void)
{
  uint64_t hash = 0;
  uint64_t hash2 = 0;
  for (uint32_t offset = 0; offset < 0x10000u; offset++) {
    hash += g_salt[offset] * ram[offset];
    hash2 += g_salt2[offset] * ram[offset];
  }
  g_ram_hash = hash;
  g_ram_hash2 = hash2;
}

static void memory_fault(int kind, uint32_t addr)
{
  struct side_run *run = &g_run[g_side];
  if (run->fault_kind == FAULT_NONE) {
    run->fault_kind = kind;
    run->fault_addr = addr;
  }
  siglongjmp(g_jmp, JMP_FAULT);
}

static void log_read(uint32_t addr, uint32_t value, unsigned size)
{
  if (!g_logging || g_side != 0 || g_in_wide_read) return;
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0xE00000u) return;
  uint32_t offset = target & 0xFFFFu;
  if (g_read_stamp[offset] == g_probe_generation) return;
  g_read_stamp[offset] = g_probe_generation;
  if (g_read_count >= READ_LOG_CAP) return;
  g_reads[g_read_count].addr = offset;
  g_reads[g_read_count].value = value;
  g_reads[g_read_count].size = (uint8_t)size;
  g_read_count++;
}

/* A candidate that reads RAM the original never reads in that state could
   key its behaviour on bytes that are random here and fixed in the game. */
static void track_ram_read(uint32_t addr, unsigned size)
{
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0xE00000u) return;
  for (unsigned index = 0; index < size; index++) {
    uint32_t offset = (target + index) & 0xFFFFu;
    if (g_side == 0) {
      g_original_read_serial[offset] = g_run_serial;
    } else if (g_original_read_serial[offset] != g_run_serial
               && !g_run[1].extra_read) {
      g_run[1].extra_read = 1;
      g_run[1].extra_read_addr = addr + index;
    }
  }
}

static uint8_t rom_byte(uint32_t addr)
{
  return addr < rom_size ? rom[addr] : 0xFFu;
}

static uint8_t raw_rd8(uint32_t addr)
{
  uint32_t value = addr & 0xFFFFFFu;
  if (value < 0x400000u) return rom_byte(value);
  if (value >= 0xE00000u) return ram[value & 0xFFFFu];
  memory_fault(FAULT_OUTSIDE, addr);
  return 0;
}

static uint16_t raw_rd16(uint32_t addr)
{
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  uint32_t value = addr & 0xFFFFFFu;
  if (value < 0x400000u)
    return (uint16_t)(((uint16_t)rom_byte(value) << 8)
                      | rom_byte(value + 1u));
  if (value >= 0xE00000u) {
    uint32_t offset = value & 0xFFFFu;
    return (uint16_t)(((uint16_t)ram[offset] << 8)
                      | ram[(offset + 1u) & 0xFFFFu]);
  }
  memory_fault(FAULT_OUTSIDE, addr);
  return 0;
}

uint8_t rd8(uint32_t addr)
{
  uint8_t value = raw_rd8(addr);
  track_ram_read(addr, 1);
  log_read(addr, value, 1);
  return value;
}

uint16_t rd16(uint32_t addr)
{
  uint16_t value = raw_rd16(addr);
  track_ram_read(addr, 2);
  log_read(addr, value, 2);
  return value;
}

uint32_t rd32(uint32_t addr)
{
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  uint32_t value = ((uint32_t)raw_rd16(addr) << 16) | raw_rd16(addr + 2u);
  track_ram_read(addr, 4);
  log_read(addr, value, 4);
  return value;
}

void wr8(uint32_t addr, uint8_t value)
{
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0x400000u) memory_fault(FAULT_ROM_WRITE, addr);
  if (target >= 0xE00000u) {
    ram_put(target & 0xFFFFu, value);
    return;
  }
  memory_fault(FAULT_OUTSIDE, addr);
}

void wr16(uint32_t addr, uint16_t value)
{
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0x400000u) memory_fault(FAULT_ROM_WRITE, addr);
  if (target >= 0xE00000u) {
    uint32_t offset = target & 0xFFFFu;
    ram_put(offset, (uint8_t)(value >> 8));
    ram_put((offset + 1u) & 0xFFFFu, (uint8_t)value);
    return;
  }
  memory_fault(FAULT_OUTSIDE, addr);
}

void wr32(uint32_t addr, uint32_t value)
{
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  wr16(addr, (uint16_t)(value >> 16));
  wr16(addr + 2u, (uint16_t)value);
}

static uint32_t pool_value(uint64_t *rng)
{
  uint64_t pick = rnd_next(rng);
  if ((pick & 3u) == 0 || CASE_POOL_COUNT == 0) return 0;
  return case_pool[(pick >> 8) % (CASE_POOL_COUNT ? CASE_POOL_COUNT : 1)];
}

static void normalise_cpu(struct cpu *out, const struct cpu *in)
{
  memcpy(out, in, sizeof *out);
  out->cycles = in->cycles + in->pending;
  out->pending = 0;
  /* SYNC and the translated INSN both set insn_pc, but at different
     boundaries inside a lump; the lint forbids a candidate to write it. */
  out->insn_pc = 0;
}

static void perturb_at_sync(size_t index, uint32_t stack_pointer)
{
  if (!g_perturb_active || index == 0) return;
  uint64_t rng = splitmix64(g_seed ^ splitmix64(g_perturb_token
                                                ^ (0x632BE59BD9B4E019ull
                                                   * (uint64_t)(index + 1u))));
  for (int item = 0; item < g_perturb_count; item++) {
    const struct read_entry *entry = &g_perturb_set[item];
    uint64_t choice = rnd_next(&rng);
    if (choice & 1u) continue;
    uint32_t value;
    if (g_addr_flags[entry->addr] & ADDR_REPAIRED) {
      uint32_t current = ram_get_sized(entry->addr, entry->size);
      value = current ^ (((uint32_t)(choice >> 8) & 0x7Fu) << 1);
    } else if (choice & 2u) {
      value = pool_value(&rng);
    } else {
      value = (uint32_t)rnd_next(&rng);
    }
    ram_put_sized(entry->addr, value, entry->size);
  }
  for (uint32_t index_below = 1; index_below <= INTERRUPT_FRAME_BYTES;
       index_below++)
    ram_put((stack_pointer - index_below) & 0xFFFFu,
            (uint8_t)rnd_next(&rng));
}

int m68k_sync(struct cpu *c, uint32_t pc);

void m68k_stack_begin(const void *base)
{
  (void)base;
}

void m68k_stack_abandon(const struct cpu *c, uint32_t slot)
{
  (void)c;
  (void)slot;
}

void m68k_hand_count(uint32_t pc)
{
  (void)pc;
}

_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  (void)reason;
  g_run[g_side].trap_pc = pc;
  siglongjmp(g_jmp, JMP_TRAP);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  (void)c;
  siglongjmp(g_jmp, JMP_TRAP);
}

_Noreturn void m68k_jump(struct cpu *c)
{
  g_run[g_side].left_pc = c->pc;
  siglongjmp(g_jmp, JMP_LEFT);
}

int m68k_resume(struct cpu *c)
{
  (void)c;
  return 0;
}

_Noreturn void m68k_run(struct cpu *c)
{
  (void)c;
  siglongjmp(g_jmp, JMP_LEFT);
}

int m68k_irq(struct cpu *c, uint32_t ret_pc)
{
  (void)c;
  (void)ret_pc;
  return 0;
}

int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc)
{
  (void)c;
  (void)ret_pc;
  return 0;
}

void m68k_reset(struct cpu *c)
{
  (void)c;
}

void m68k_set_sr(struct cpu *c, uint16_t sr)
{
  (void)c;
  (void)sr;
}

void m68k_trace(struct cpu *c, uint32_t pc)
{
  (void)c;
  (void)pc;
  die("the candidate was built with the trace hook; verify-leaf observes "
      "SYNC through m68k_sync");
}

static void grow_log(struct side_run *run)
{
  size_t capacity = run->capacity ? run->capacity * 2 : 4096;
  if (capacity > SYNC_CAP) capacity = SYNC_CAP;
  if (capacity <= run->capacity) siglongjmp(g_jmp, JMP_BUDGET);
  struct sync_record *log = realloc(run->log, capacity * sizeof *log);
  if (log == NULL) die("out of memory for the sync log");
  run->log = log;
  run->capacity = capacity;
}

static void append_sync(int side, struct cpu *c, uint32_t pc)
{
  struct side_run *run = &g_run[side];
  if (run->count == run->capacity) {
    if (run->capacity == SYNC_CAP) {
      run->budget_kind = 2;
      siglongjmp(g_jmp, JMP_BUDGET);
    }
    grow_log(run);
  }
  struct sync_record *record = &run->log[run->count];
  record->pc = pc;
  normalise_cpu(&record->cpu, c);
  record->ram_hash = g_ram_hash;
  record->ram_hash2 = g_ram_hash2;
  if (g_capture_active && g_capture_side == side
      && g_capture_index == (int)run->count) {
    memcpy(g_capture_ram, ram, sizeof g_capture_ram);
    siglongjmp(g_jmp, JMP_CAPTURE);
  }
  run->count++;
  perturb_at_sync(run->count - 1u, c->a[7]);
}

int m68k_sync(struct cpu *c, uint32_t pc)
{
  if (g_side != 1) die("m68k_sync called on the original side");
  append_sync(1, c, pc);
  return 0;
}

static void record_transition(struct side_run *run, int from_slot,
                              int to_slot)
{
  uint32_t target = case_insns[to_slot];
  int found = 0;
  for (int edge = g_edge_head[from_slot]; edge >= 0;
       edge = g_edge_next[edge]) {
    if (case_edges[edge].to != target) continue;
    run->edge_seen[edge] = 1;
    if (g_edge_loop[edge] >= 0)
      run->loop_count[g_edge_loop[edge]]++;
    found = 1;
  }
  if (!found) {
    run->left_pc = case_insns[from_slot];
    siglongjmp(g_jmp, JMP_LEFT);
  }
}

void verify_leaf_original_insn(struct cpu *c, uint32_t pc)
{
  struct side_run *run = &g_run[0];
  run->insns++;
  if (run->insns > g_insn_budget) {
    run->budget_kind = 1;
    siglongjmp(g_jmp, JMP_BUDGET);
  }
  int slot = find_slot(pc);
  if (slot < 0) {
    run->left_pc = pc;
    siglongjmp(g_jmp, JMP_LEFT);
  }
  if (g_previous_slot >= 0) record_transition(run, g_previous_slot, slot);
  g_previous_slot = slot;
  run->insn_seen[slot] = 1;
  if (g_sync_slot[slot]) append_sync(0, c, pc);
}

/* The game reaches RAM as 0x00FFxxxx (absolute long), 0xFFFFxxxx (sign-extended
   word) and occasionally a 0x00E0xxxx mirror; all three appear so that a
   candidate cannot tell the harness from the game by an address's high bits. */
static const uint32_t ram_form_bases[] = {0x00FF0000u, 0xFFFF0000u,
                                          0x00E00000u};

static uint32_t ram_address_form(uint64_t *state, uint32_t offset)
{
  return ram_form_bases[rnd_next(state) % 3u] | (offset & 0x0000FFFFu);
}

static uint32_t biased_address(uint64_t *state)
{
  uint32_t choice = (uint32_t)(rnd_next(state) % 100u);
  if (choice < 85u)
    return ram_address_form(state,
                            (uint32_t)rnd_next(state) & 0x0000FFFEu);
  if (choice < 95u) {
    uint32_t limit = rom_size >= 2u ? rom_size / 2u : 1u;
    return ((uint32_t)(rnd_next(state) % limit)) * 2u;
  }
  return (uint32_t)rnd_next(state) & 0x00FFFFFEu;
}

static void apply_directed(uint64_t token)
{
  uint32_t line = (uint32_t)((token >> 32) & 0xFFFFu);
  if (line >= DIRECTED_STATE_COUNT) return;
  const struct directed_state *state = &directed_states[line];
  for (unsigned index = 0; index < state->count; index++) {
    const struct directed_constraint *item =
        &directed_constraints[state->first + index];
    switch (item->kind) {
    case DIR_D32:
      g_cpu.d[item->reg] = item->value;
      break;
    case DIR_DW:
      g_cpu.d[item->reg] = (g_cpu.d[item->reg] & 0xFFFF0000u)
                           | (item->value & 0xFFFFu);
      break;
    case DIR_DB:
      g_cpu.d[item->reg] = (g_cpu.d[item->reg] & 0xFFFFFF00u)
                           | (item->value & 0xFFu);
      break;
    case DIR_A32:
      g_cpu.a[item->reg] = item->value;
      break;
    case DIR_A_RAM:
      g_cpu.a[item->reg] = ram_form_bases[(token >> 48) % 3u]
                           | (item->value & 0xFFFEu);
      break;
    case DIR_A_ROM:
      g_cpu.a[item->reg] = item->value & 0x00FFFFFEu;
      break;
    case DIR_CCR:
      g_cpu.x = (uint8_t)((item->value >> 4) & 1u);
      g_cpu.n = (uint8_t)((item->value >> 3) & 1u);
      g_cpu.z = (uint8_t)((item->value >> 2) & 1u);
      g_cpu.v = (uint8_t)((item->value >> 1) & 1u);
      g_cpu.c = (uint8_t)(item->value & 1u);
      break;
    case DIR_RAM8:
      ram_put(item->reg, (uint8_t)item->value);
      break;
    case DIR_RAM16:
      ram_put(item->reg, (uint8_t)(item->value >> 8));
      ram_put((item->reg + 1u) & 0xFFFFu, (uint8_t)item->value);
      break;
    case DIR_RAM32:
      ram_put(item->reg, (uint8_t)(item->value >> 24));
      ram_put((item->reg + 1u) & 0xFFFFu, (uint8_t)(item->value >> 16));
      ram_put((item->reg + 2u) & 0xFFFFu, (uint8_t)(item->value >> 8));
      ram_put((item->reg + 3u) & 0xFFFFu, (uint8_t)item->value);
      break;
    default:
      die("unknown directed constraint");
    }
  }
}

static void randomise_time(struct cpu *cpu, uint64_t *state)
{
  cpu->cycles = (int64_t)(rnd_next(state) & 0xFFFFFFFFFFull);
  cpu->pending = (int64_t)(rnd_next(state) % 2048u);
  /* cycle_end at or below cycles makes every SYNC of the candidate call
     m68k_sync, which is where the harness observes it. */
  cpu->cycle_end = cpu->cycles - (int64_t)(rnd_next(state) & 0xFFFFu);
  /* The refresh deadline lands within 4096 mclk of the start, so that a
     refresh-skip test (MOVEM.L, DIVU/DIVS, register shifts) can go either
     way.  It reuses bits of cycles instead of drawing, so that the random
     stream of every other field stays as it was. */
  cpu->refresh_deadline = cpu->cycles + ((cpu->cycles >> 8) & 0xFFF);
}

static void randomise_cpu(uint64_t *state)
{
  uint8_t *bytes = (uint8_t *)&g_cpu;
  for (size_t index = 0; index < sizeof g_cpu; index++)
    bytes[index] = (uint8_t)rnd_next(state);
  for (int index = 0; index < 7; index++)
    g_cpu.a[index] = biased_address(state);
  g_cpu.a[7] = ram_address_form(
      state, 0x00000800u + ((uint32_t)rnd_next(state) & 0x0000F7FEu));
  g_cpu.x &= 1u;
  g_cpu.n &= 1u;
  g_cpu.z &= 1u;
  g_cpu.v &= 1u;
  g_cpu.c &= 1u;
  g_cpu.s &= 1u;
  g_cpu.imask &= 7u;
  g_cpu.irq &= 7u;
  randomise_time(&g_cpu, state);
}

static void build_state(uint64_t token)
{
  uint64_t state = splitmix64(g_seed ^ splitmix64(token ^ 0x51ED2701u));
  randomise_cpu(&state);
  for (uint32_t offset = 0; offset < 0x10000u; offset += 8u) {
    uint64_t value = rnd_next(&state);
    for (unsigned index = 0; index < 8; index++)
      ram[offset + index] = (uint8_t)(value >> (8 * index));
  }
  ram_hash_reset();
  if ((token & 0xFF00000000000000ull) == DIRECTED_TAG)
    apply_directed(token);

  memcpy(&g_start_cpu, &g_cpu, sizeof g_start_cpu);
  memcpy(g_start_ram, ram, sizeof g_start_ram);
  g_start_hash = g_ram_hash;
  g_start_hash2 = g_ram_hash2;
}

static void load_start(void)
{
  memcpy(&g_cpu, &g_start_cpu, sizeof g_cpu);
  memcpy(ram, g_start_ram, sizeof g_start_ram);
  g_ram_hash = g_start_hash;
  g_ram_hash2 = g_start_hash2;
}

static void reset_side(int side)
{
  struct side_run *run = &g_run[side];
  run->count = 0;
  run->insns = 0;
  run->fault_kind = FAULT_NONE;
  run->fault_addr = 0;
  run->trap_pc = 0;
  run->left_pc = 0;
  run->budget_kind = 0;
  run->extra_read = 0;
  run->extra_read_addr = 0;
  memset(run->insn_seen, 0, CASE_INSN_COUNT);
  memset(run->edge_seen, 0, CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1);
  memset(run->loop_count, 0,
         (CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1) * sizeof(uint32_t));
}

static void flag_address(uint32_t offset, uint8_t flag)
{
  offset &= 0xFFFFu;
  if (g_addr_flags[offset] == 0) g_flagged[g_flagged_count++] = (uint16_t)offset;
  g_addr_flags[offset] |= flag;
}

static void clear_address_flags(void)
{
  for (int index = 0; index < g_flagged_count; index++)
    g_addr_flags[g_flagged[index]] = 0;
  g_flagged_count = 0;
}

static int invalid_from_jump(int code)
{
  switch (code) {
  case JMP_FAULT: return INVALID_FAULT;
  case JMP_TRAP: return INVALID_TRAP;
  case JMP_BUDGET: return INVALID_BUDGET;
  case JMP_LEFT: return INVALID_LEFT;
  case JMP_ALARM: return INVALID_TIMEOUT;
  default: return INVALID_OTHER;
  }
}

static int run_original_side(void)
{
  reset_side(0);
  g_side = 0;
  g_previous_slot = -1;
  g_capture_active = 0;
  load_start();
  g_candidate_blocks = 0;
  int code = sigsetjmp(g_jmp, 1);
  if (code == 0) {
    alarm(STATE_ALARM_SECONDS);
    call_original(&g_cpu);
    alarm(0);
    return 0;
  }
  alarm(0);
  return code;
}

static int probe_original(void)
{
  g_logging = 1;
  g_in_wide_read = 0;
  g_read_count = 0;
  g_probe_generation++;
  int saved_perturb = g_perturb_active;
  g_perturb_active = 0;
  int code = run_original_side();
  g_perturb_active = saved_perturb;
  g_logging = 0;
  g_probe_fault_addr = g_run[0].fault_addr;
  g_probe_fault_kind = g_run[0].fault_kind;
  return code;
}

static int repair_pointer(uint32_t fault_addr, uint64_t *rng)
{
  for (int index = g_read_count - 1; index >= 0; index--) {
    const struct read_entry *read = &g_reads[index];
    if (read->size == 1) continue;
    if (g_addr_flags[read->addr] & ADDR_REPAIRED) continue;
    uint32_t loaded = read->size == 2
                      ? (uint32_t)(int32_t)(int16_t)read->value : read->value;
    int64_t delta = (int64_t)(int32_t)(fault_addr - loaded);
    if (delta < -0x8000 || delta > 0x7FFF) continue;
    for (int attempt = 0; attempt < 16; attempt++) {
      uint32_t random = (uint32_t)rnd_next(rng);
      uint32_t value;
      if (read->size == 2)
        value = 0x8000u | (random & 0x7FFFu);
      else
        value = ((random >> 16) & 1u ? 0xFFFF0000u : 0x00FF0000u)
                | (random & 0xFFFFu);
      uint32_t pointer = read->size == 2
                         ? (uint32_t)(int32_t)(int16_t)value : value;
      uint32_t target = pointer + (uint32_t)delta;
      if (target & 1u) {
        value ^= 1u;
        target ^= 1u;
      }
      uint32_t low = target & 0xFFFFFFu;
      if (low < 0xE00000u || (low & 0xFFFFu) > 0xFFF0u) continue;
      start_put_sized(read->addr, value, read->size);
      flag_address(read->addr, ADDR_REPAIRED);
      return 1;
    }
  }
  return 0;
}

static int mutate_reads(uint64_t *rng)
{
  int changed = 0;
  for (int index = 0; index < g_read_count; index++) {
    const struct read_entry *read = &g_reads[index];
    if (g_addr_flags[read->addr] & (ADDR_MUTATED | ADDR_REPAIRED)) continue;
    flag_address(read->addr, ADDR_MUTATED);
    if ((rnd_next(rng) & 3u) == 0) continue;
    start_put_sized(read->addr, pool_value(rng), read->size);
    changed = 1;
  }
  return changed;
}

static void mutate_registers(uint64_t *rng)
{
  for (int index = 0; index < 8; index++) {
    uint64_t choice = rnd_next(rng);
    if (choice & 1u) continue;
    uint32_t value = pool_value(rng);
    switch ((choice >> 1) % 3u) {
    case 0:
      g_start_cpu.d[index] = (g_start_cpu.d[index] & 0xFFFFFF00u)
                             | (value & 0xFFu);
      break;
    case 1:
      g_start_cpu.d[index] = (g_start_cpu.d[index] & 0xFFFF0000u)
                             | (value & 0xFFFFu);
      break;
    default:
      g_start_cpu.d[index] = value;
      break;
    }
  }
}

static uint64_t focus_parent(uint64_t token)
{
  return (token >> 24) & 0xFFFFFFFFull;
}

/* A neighbour keeps the parent's addresses and most of the bytes and
   registers its path depends on, and re-randomises everything else, so a
   rare edge the independent sample reached is exercised on varied data. */
static void mutate_neighbour(uint64_t *rng)
{
  g_mark_generation++;
  for (int index = 0; index < g_read_count; index++)
    for (unsigned byte = 0; byte < g_reads[index].size; byte++)
      g_mark_serial[(g_reads[index].addr + byte) & 0xFFFFu] = g_mark_generation;
  for (uint32_t offset = 0; offset < 0x10000u; offset += 8u) {
    uint64_t value = rnd_next(rng);
    for (unsigned index = 0; index < 8; index++)
      if (g_mark_serial[offset + index] != g_mark_generation)
        start_put(offset + index, (uint8_t)(value >> (8 * index)));
  }
  for (int index = 0; index < g_read_count; index++) {
    const struct read_entry *read = &g_reads[index];
    uint64_t choice = rnd_next(rng);
    uint32_t current = start_get_sized(read->addr, read->size);
    uint32_t value = current;
    if (g_addr_flags[read->addr] & ADDR_REPAIRED) {
      if ((choice & 3u) == 0) value ^= ((uint32_t)(choice >> 8) & 0x7Fu) << 1;
    } else if ((choice & 7u) < 2u) {
      value ^= 1u << ((choice >> 8) % (8u * read->size));
    } else if ((choice & 7u) == 2u) {
      value = pool_value(rng);
    }
    if (value != current) start_put_sized(read->addr, value, read->size);
  }
  for (int index = 0; index < 8; index++) {
    uint64_t choice = rnd_next(rng);
    uint32_t random = (uint32_t)rnd_next(rng);
    switch (choice % 6u) {
    case 0:
      g_start_cpu.d[index] ^= 1u << ((choice >> 8) & 31u);
      break;
    case 1:
      g_start_cpu.d[index] = (random & 0xFFFFFF00u)
                             | (g_start_cpu.d[index] & 0xFFu);
      break;
    case 2:
      g_start_cpu.d[index] = (random & 0xFFFF0000u)
                             | (g_start_cpu.d[index] & 0xFFFFu);
      break;
    default:
      break;
    }
  }
  if (rnd_next(rng) & 1u) {
    uint64_t flags = rnd_next(rng);
    g_start_cpu.x = (uint8_t)(flags & 1u);
    g_start_cpu.n = (uint8_t)((flags >> 1) & 1u);
    g_start_cpu.z = (uint8_t)((flags >> 2) & 1u);
    g_start_cpu.v = (uint8_t)((flags >> 3) & 1u);
    g_start_cpu.c = (uint8_t)((flags >> 4) & 1u);
  }
  uint64_t other = rnd_next(rng);
  g_start_cpu.s = (uint8_t)(other & 1u);
  g_start_cpu.imask = (uint8_t)((other >> 1) & 7u);
  g_start_cpu.irq = (uint8_t)((other >> 4) & 7u);
  g_start_cpu.usp = (uint32_t)(other >> 32);
  randomise_time(&g_start_cpu, rng);
}

static int prepare_state(uint64_t token, int kind);

static int prepare_focus_state(uint64_t token)
{
  if (!prepare_state(focus_parent(token), KIND_GENERATED)) return 0;
  uint64_t rng = splitmix64(g_seed ^ splitmix64(token ^ 0xF0C05EEDu));
  mutate_neighbour(&rng);
  int code = probe_original();
  if (code != 0) {
    g_invalid_reason = invalid_from_jump(code);
    return 0;
  }
  g_perturb_count = g_read_count;
  memcpy(g_perturb_set, g_reads, (size_t)g_read_count * sizeof g_reads[0]);
  return 1;
}

static int prepare_state(uint64_t token, int kind)
{
  if (kind == KIND_FOCUSED) return prepare_focus_state(token);
  build_state(token);
  clear_address_flags();
  g_state_repairs = 0;
  g_state_mutation_rounds = 0;
  uint64_t rng = splitmix64(g_seed ^ splitmix64(token ^ 0xB0D4A11Eu));
  if (g_state_boundary) mutate_registers(&rng);
  for (;;) {
    int code = probe_original();
    if (code == JMP_FAULT && kind == KIND_GENERATED
        && g_state_repairs < MAX_REPAIRS
        && repair_pointer(g_probe_fault_addr, &rng)) {
      g_state_repairs++;
      continue;
    }
    if (code != 0) {
      g_invalid_reason = invalid_from_jump(code);
      return 0;
    }
    if (g_state_boundary && g_state_mutation_rounds < MUTATION_ROUNDS
        && mutate_reads(&rng)) {
      g_state_mutation_rounds++;
      continue;
    }
    break;
  }
  g_perturb_count = g_read_count;
  memcpy(g_perturb_set, g_reads, (size_t)g_read_count * sizeof g_reads[0]);
  return 1;
}

static uint64_t field_element(const struct cpu *cpu, const struct cpu_field *field,
                              size_t element)
{
  const uint8_t *base = (const uint8_t *)cpu + field->offset
                        + element * field->element;
  switch (field->element) {
  case 1: return *base;
  case 2: { uint16_t value; memcpy(&value, base, 2); return value; }
  case 4: { uint32_t value; memcpy(&value, base, 4); return value; }
  default: { uint64_t value; memcpy(&value, base, 8); return value; }
  }
}

enum { FIELD_REGISTER, FIELD_FLAG, FIELD_TIME, FIELD_OTHER };

static int field_class(const struct cpu_field *field)
{
  if (strcmp(field->name, "d") == 0 || strcmp(field->name, "a") == 0)
    return FIELD_REGISTER;
  if (field->size == 1 && field->name[1] == '\0'
      && strchr("xnzvc", field->name[0]) != NULL)
    return FIELD_FLAG;
  if (strcmp(field->name, "cycles") == 0) return FIELD_TIME;
  return FIELD_OTHER;
}

static int compare_cpu_class(const struct cpu *original,
                             const struct cpu *candidate, int wanted,
                             struct failure *failure)
{
  for (int index = 0; index < CPU_FIELD_COUNT; index++) {
    const struct cpu_field *field = &cpu_fields[index];
    if (field_class(field) != wanted) continue;
    size_t elements = field->size / field->element;
    for (size_t element = 0; element < elements; element++) {
      uint64_t left = field_element(original, field, element);
      uint64_t right = field_element(candidate, field, element);
      if (left == right) continue;
      if (wanted == FIELD_TIME) {
        failure->kind = FAIL_TIME;
        failure->original_time = (int64_t)left;
        failure->candidate_time = (int64_t)right;
        return 0;
      }
      failure->kind = wanted == FIELD_REGISTER ? FAIL_REGISTER
                      : wanted == FIELD_FLAG ? FAIL_FLAG
                      : strcmp(field->name, "pc") == 0 ? FAIL_REGISTER
                      : FAIL_CPU;
      if (elements > 1)
        snprintf(failure->field, sizeof failure->field, "%s%zu",
                 field->name, element);
      else
        snprintf(failure->field, sizeof failure->field, "%s", field->name);
      failure->original_value = left;
      failure->candidate_value = right;
      return 0;
    }
  }
  return 1;
}

static int compare_cpus(const struct cpu *original, const struct cpu *candidate,
                        int (*ram_check)(struct failure *),
                        struct failure *failure)
{
  if (!compare_cpu_class(original, candidate, FIELD_REGISTER, failure))
    return 0;
  if (!compare_cpu_class(original, candidate, FIELD_FLAG, failure)) return 0;
  if (!compare_cpu_class(original, candidate, FIELD_TIME, failure)) return 0;
  if (ram_check != NULL && !ram_check(failure)) return 0;
  return compare_cpu_class(original, candidate, FIELD_OTHER, failure);
}

static const struct sync_record *g_compare_left;
static const struct sync_record *g_compare_right;

static int compare_record_ram(struct failure *failure)
{
  if (g_compare_left->ram_hash == g_compare_right->ram_hash
      && g_compare_left->ram_hash2 == g_compare_right->ram_hash2)
    return 1;
  failure->kind = FAIL_RAM;
  return 0;
}

static int compare_sync_prefix(struct failure *failure)
{
  size_t common = g_run[0].count < g_run[1].count
                  ? g_run[0].count : g_run[1].count;
  for (size_t index = 0; index < common; index++) {
    const struct sync_record *original = &g_run[0].log[index];
    const struct sync_record *candidate = &g_run[1].log[index];
    failure->index = index;
    failure->original_pc = original->pc;
    failure->candidate_pc = candidate->pc;
    if (original->pc != candidate->pc) {
      failure->kind = FAIL_SYNC_PC;
      return 0;
    }
    g_compare_left = original;
    g_compare_right = candidate;
    if (!compare_cpus(&original->cpu, &candidate->cpu, compare_record_ram,
                      failure))
      return 0;
  }
  if (g_run[1].count > g_run[0].count) {
    failure->kind = FAIL_EXTRA_SYNC;
    failure->index = g_run[0].count;
    failure->candidate_pc = g_run[1].log[g_run[0].count].pc;
    return 0;
  }
  if (g_run[0].count > g_run[1].count) {
    failure->kind = FAIL_MISSING_SYNC;
    failure->index = g_run[1].count;
    failure->original_pc = g_run[0].log[g_run[1].count].pc;
    return 0;
  }
  return 1;
}

static int64_t cpu_time(const struct cpu *cpu)
{
  return cpu->cycles + cpu->pending;
}

static int check_lumps(struct failure *failure)
{
  if (g_run[0].count == 0) {
    failure->kind = FAIL_MISSING_SYNC;
    return 0;
  }
  for (size_t index = 1; index < g_run[0].count; index++) {
    int64_t from_time = g_run[0].log[index - 1].cpu.cycles;
    int64_t to_time = g_run[0].log[index].cpu.cycles;
    int64_t lump = to_time - from_time;
    if (lump < 0 || lump > LUMP_LIMIT) {
      failure->kind = FAIL_LUMP;
      failure->index = index - 1;
      failure->original_time = lump;
      failure->original_pc = g_run[0].log[index - 1].pc;
      failure->candidate_pc = g_run[0].log[index].pc;
      return 0;
    }
    if (lump > g_max_lump) {
      g_max_lump = lump;
      g_max_lump_from = g_run[0].log[index - 1].pc;
      g_max_lump_to = g_run[0].log[index].pc;
    }
  }
  int64_t final_time = cpu_time(&g_run[0].final_cpu);
  int64_t lump = final_time - g_run[0].log[g_run[0].count - 1].cpu.cycles;
  if (lump < 0 || lump > LUMP_LIMIT) {
    failure->kind = FAIL_LUMP;
    failure->index = g_run[0].count - 1;
    failure->original_time = lump;
    failure->original_pc = g_run[0].log[g_run[0].count - 1].pc;
    return 0;
  }
  if (lump > g_max_lump) {
    g_max_lump = lump;
    g_max_lump_from = g_run[0].log[g_run[0].count - 1].pc;
    g_max_lump_to = 0;
  }
  return 1;
}

static int compare_final_ram(struct failure *failure)
{
  for (uint32_t offset = 0; offset < 0x10000u; offset++) {
    if (g_run[0].final_ram[offset] == g_run[1].final_ram[offset]) continue;
    failure->kind = FAIL_RAM;
    failure->index = SIZE_MAX;
    failure->ram_address = offset;
    failure->original_byte = g_run[0].final_ram[offset];
    failure->candidate_byte = g_run[1].final_ram[offset];
    return 0;
  }
  return 1;
}

static int compare_return(struct failure *failure)
{
  struct cpu original;
  struct cpu candidate;
  normalise_cpu(&original, &g_run[0].final_cpu);
  normalise_cpu(&candidate, &g_run[1].final_cpu);
  failure->index = SIZE_MAX;
  return compare_cpus(&original, &candidate, compare_final_ram, failure);
}

static void choose_state_flags(uint64_t token, int kind)
{
  if (kind == KIND_DIRECTED) {
    g_state_boundary = 0;
    g_state_perturbed = (int)(token & 1u);
  } else if (kind == KIND_FOCUSED) {
    g_state_boundary = (int)(focus_parent(token) & 1u);
    g_state_perturbed = (int)(token & 1u);
  } else {
    g_state_boundary = (int)(token & 1u);
    g_state_perturbed = (int)((token >> 1) & 1u);
  }
}

static int run_one(uint64_t token, int kind, struct failure *failure)
{
  g_current_token = token;
  choose_state_flags(token, kind);
  g_perturb_active = 0;
  if (!prepare_state(token, kind)) return 0;
  g_perturb_active = g_state_perturbed;
  g_perturb_token = token;

  g_run_serial++;
  int code = run_original_side();
  if (code != 0) {
    g_invalid_reason = g_perturb_active ? INVALID_PERTURBED_FAULT
                                        : invalid_from_jump(code);
    g_perturb_active = 0;
    return 0;
  }
  memcpy(&g_run[0].final_cpu, &g_cpu, sizeof g_cpu);
  memcpy(g_run[0].final_ram, ram, sizeof g_run[0].final_ram);

  if (!check_lumps(failure)) {
    g_perturb_active = 0;
    return -1;
  }

  reset_side(1);
  g_side = 1;
  g_capture_active = 0;
  load_start();
  g_candidate_blocks = 0;
  code = sigsetjmp(g_jmp, 1);
  if (code == 0) {
    alarm(STATE_ALARM_SECONDS);
    call_candidate(&g_cpu);
    alarm(0);
  } else {
    alarm(0);
    g_perturb_active = 0;
    failure->kind = code == JMP_FAULT ? FAIL_CANDIDATE_FAULT
                   : code == JMP_TRAP ? FAIL_CANDIDATE_TRAP
                   : code == JMP_BUDGET ? FAIL_CANDIDATE_BUDGET
                   : code == JMP_ALARM ? FAIL_CANDIDATE_TIMEOUT
                   : FAIL_LEFT_FUNCTION;
    failure->original_pc = g_run[1].fault_addr;
    return -1;
  }
  g_perturb_active = 0;
  memcpy(&g_run[1].final_cpu, &g_cpu, sizeof g_cpu);
  memcpy(g_run[1].final_ram, ram, sizeof g_run[1].final_ram);

  if (!compare_sync_prefix(failure)) return -1;
  if (!compare_return(failure)) return -1;
  if (g_run[1].extra_read) {
    failure->kind = FAIL_EXTRA_READ;
    failure->index = SIZE_MAX;
    failure->ram_address = g_run[1].extra_read_addr;
    return -1;
  }
  return 1;
}

static int capture_sync(int side, uint64_t token, int kind, size_t index,
                        uint8_t *out)
{
  choose_state_flags(token, kind);
  g_perturb_active = 0;
  if (!prepare_state(token, kind)) return 0;
  g_perturb_active = g_state_perturbed;
  g_perturb_token = token;
  reset_side(side);
  g_side = side;
  g_previous_slot = -1;
  g_capture_active = 1;
  g_capture_side = side;
  g_capture_index = (int)index;
  load_start();
  g_candidate_blocks = 0;
  int code = sigsetjmp(g_jmp, 1);
  if (code == 0) {
    alarm(STATE_ALARM_SECONDS);
    if (side == 0) call_original(&g_cpu);
    else call_candidate(&g_cpu);
    alarm(0);
  } else {
    alarm(0);
  }
  g_capture_active = 0;
  g_perturb_active = 0;
  if (code == JMP_CAPTURE) {
    memcpy(out, g_capture_ram, sizeof g_capture_ram);
    return 1;
  }
  return 0;
}

static const char *fault_name(int kind)
{
  switch (kind) {
  case FAULT_ODD: return "odd word/long address";
  case FAULT_ROM_WRITE: return "write to ROM";
  case FAULT_OUTSIDE: return "address outside ROM/RAM";
  default: return "no fault";
  }
}

static void print_registers_before(void)
{
  printf("  registers before:");
  for (int index = 0; index < 8; index++)
    printf(" d%d=%08" PRIX32, index, g_start_cpu.d[index]);
  printf("\n");
  printf("                  ");
  for (int index = 0; index < 8; index++)
    printf(" a%d=%08" PRIX32, index, g_start_cpu.a[index]);
  printf("\n");
  printf("  pc=%08" PRIX32 " sr=%04X s=%u imask=%u irq=%u usp=%08" PRIX32
         " ccr=%04X x=%u n=%u z=%u v=%u c=%u\n",
         g_start_cpu.pc, (unsigned)m68k_get_sr(&g_start_cpu),
         g_start_cpu.s, g_start_cpu.imask, g_start_cpu.irq, g_start_cpu.usp,
         (unsigned)m68k_get_ccr(&g_start_cpu),
         g_start_cpu.x, g_start_cpu.n, g_start_cpu.z, g_start_cpu.v,
         g_start_cpu.c);
  printf("  state: boundary=%d perturbed=%d pointer_repairs=%d "
         "mutation_rounds=%d\n", g_state_boundary, g_state_perturbed,
         g_state_repairs, g_state_mutation_rounds);
  printf("  RAM the original read (offset=value before the call):");
  int shown = 0;
  for (int index = 0; index < g_perturb_count && shown < 24; index++, shown++) {
    const struct read_entry *read = &g_perturb_set[index];
    printf(" %04" PRIX32 "=%0*" PRIX32, read->addr, (int)read->size * 2,
           start_get_sized(read->addr, read->size));
  }
  printf("%s\n", g_perturb_count > shown ? " ..." : "");
}

static void print_ram_difference(const uint8_t *original,
                                 const uint8_t *candidate)
{
  for (uint32_t offset = 0; offset < 0x10000u; offset++) {
    if (original[offset] == candidate[offset]) continue;
    printf("  first difference: ram[0x%04" PRIX32 "] original=%02X "
           "candidate=%02X\n", offset, original[offset], candidate[offset]);
    return;
  }
  printf("  first difference: the RAM hashes differ but the bytes are equal\n");
}

static const char *failure_name(int kind)
{
  switch (kind) {
  case FAIL_SYNC_PC: return "sync_sequence";
  case FAIL_EXTRA_SYNC: return "extra_sync";
  case FAIL_MISSING_SYNC: return "missing_sync";
  case FAIL_REGISTER: return "register";
  case FAIL_FLAG: return "flag";
  case FAIL_TIME: return "time";
  case FAIL_RAM: return "ram";
  case FAIL_CPU: return "cpu";
  case FAIL_LUMP: return "lump";
  case FAIL_CANDIDATE_FAULT: return "candidate_fault";
  case FAIL_CANDIDATE_TRAP: return "candidate_trap";
  case FAIL_CANDIDATE_BUDGET: return "candidate_budget";
  case FAIL_CANDIDATE_TIMEOUT: return "candidate_timeout";
  case FAIL_LEFT_FUNCTION: return "left_function";
  case FAIL_EXTRA_READ: return "extra_read";
  default: return "unknown";
  }
}

static void format_reason(const struct failure *failure, char *buffer,
                          size_t size)
{
  if (failure->kind == FAIL_REGISTER || failure->kind == FAIL_FLAG
      || failure->kind == FAIL_CPU)
    snprintf(buffer, size, "%s_%s", failure_name(failure->kind),
             failure->field);
  else
    snprintf(buffer, size, "%s", failure_name(failure->kind));
}

static void print_failure(const struct failure *failure, int kind)
{
  char seed_text[32];
  if (g_seed_hidden)
    snprintf(seed_text, sizeof seed_text, "(hidden seed)");
  else
    snprintf(seed_text, sizeof seed_text, "%" PRIu64, g_seed);
  printf("state token=%" PRIu64 " (seed=%s) %s\n",
         g_current_token, seed_text,
         kind == KIND_DIRECTED ? "directed"
         : kind == KIND_FOCUSED ? "focused (a neighbour of a generated state)"
         : "generated");
  if (kind == KIND_FOCUSED)
    printf("  parent generated state token=%" PRIu64 "\n",
           focus_parent(g_current_token));
  print_registers_before();
  const char *where = failure->index == SIZE_MAX ? "the return"
                      : "this sync point";
  switch (failure->kind) {
  case FAIL_SYNC_PC:
    printf("  sync sequence differs at #%zu original pc=%06" PRIX32
           " candidate pc=%06" PRIX32 "\n", failure->index,
           failure->original_pc, failure->candidate_pc);
    break;
  case FAIL_EXTRA_SYNC:
    printf("  extra SYNC at #%zu candidate pc=%06" PRIX32 "\n",
           failure->index, failure->candidate_pc);
    break;
  case FAIL_MISSING_SYNC:
    printf("  missing SYNC at #%zu original pc=%06" PRIX32 "\n",
           failure->index, failure->original_pc);
    break;
  case FAIL_REGISTER:
  case FAIL_CPU:
    if (failure->index != SIZE_MAX)
      printf("  record index %zu pc=%06" PRIX32 "\n", failure->index,
             failure->original_pc);
    printf("  first difference at %s: %s %s original=%08" PRIX64
           " candidate=%08" PRIX64 "\n", where,
           failure->kind == FAIL_CPU ? "cpu field" : "register",
           failure->field, failure->original_value,
           failure->candidate_value);
    break;
  case FAIL_FLAG:
    if (failure->index != SIZE_MAX)
      printf("  record index %zu pc=%06" PRIX32 "\n", failure->index,
             failure->original_pc);
    printf("  first difference at %s: flag %s original=%" PRIu64
           " candidate=%" PRIu64 "\n", where, failure->field,
           failure->original_value, failure->candidate_value);
    break;
  case FAIL_TIME:
    if (failure->index != SIZE_MAX)
      printf("  record index %zu pc=%06" PRIX32 "\n", failure->index,
             failure->original_pc);
    printf("  first difference at %s: time original=%" PRId64
           " candidate=%" PRId64 "\n", where,
           failure->original_time, failure->candidate_time);
    break;
  case FAIL_RAM: {
    if (failure->index != SIZE_MAX)
      printf("  record index %zu pc=%06" PRIX32 "\n", failure->index,
             failure->original_pc);
    printf("  first difference at %s: RAM differs\n", where);
    if (failure->index == SIZE_MAX) {
      print_ram_difference(g_run[0].final_ram, g_run[1].final_ram);
    } else {
      static uint8_t original[0x10000];
      static uint8_t candidate[0x10000];
      uint64_t token = g_current_token;
      int have_original = capture_sync(0, token, kind, failure->index,
                                       original);
      int have_candidate = capture_sync(1, token, kind, failure->index,
                                        candidate);
      if (have_original && have_candidate)
        print_ram_difference(original, candidate);
      else
        printf("  could not capture the RAM at that sync point\n");
    }
    break;
  }
  case FAIL_LUMP:
    printf("  lump from %06" PRIX32 " to %06" PRIX32 " is %" PRId64
           " clocks, more than %d\n", failure->original_pc,
           failure->candidate_pc, failure->original_time, LUMP_LIMIT);
    break;
  case FAIL_CANDIDATE_FAULT:
    printf("  candidate access fault: %s at %08" PRIX32 " (the original "
           "state is valid)\n", fault_name(g_run[1].fault_kind),
           g_run[1].fault_addr);
    break;
  case FAIL_CANDIDATE_TRAP:
    printf("  candidate trapped at %06" PRIX32 "\n", g_run[1].trap_pc);
    break;
  case FAIL_CANDIDATE_BUDGET:
    printf("  candidate exceeded the instruction or sync budget\n");
    break;
  case FAIL_CANDIDATE_TIMEOUT:
    printf("  candidate did not terminate within %d seconds\n",
           STATE_ALARM_SECONDS);
    break;
  case FAIL_LEFT_FUNCTION:
    printf("  candidate left the function\n");
    break;
  case FAIL_EXTRA_READ:
    printf("  candidate read RAM at %08" PRIX32 ", a byte the original did "
           "not read in this state; read only what the original reads\n",
           failure->ram_address);
    break;
  default:
    printf("  comparison failed\n");
    break;
  }
}

static void commit_coverage(int run_kind, uint64_t token)
{
  int kind = run_kind == KIND_DIRECTED ? KIND_DIRECTED : KIND_GENERATED;
  for (int slot = 0; slot < CASE_INSN_COUNT; slot++)
    if (g_run[0].insn_seen[slot]) g_insn_states[kind][slot]++;
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
    if (!g_run[0].edge_seen[edge]) continue;
    g_edge_states[kind][edge]++;
    if (run_kind == KIND_FOCUSED) g_edge_focused[edge]++;
    if (run_kind == KIND_GENERATED
        && g_edge_parent_count[edge] < PARENTS_PER_EDGE)
      g_edge_parent[edge][g_edge_parent_count[edge]++] = token;
  }
  for (int loop = 0; loop < CASE_LOOP_COUNT; loop++) {
    if (!g_run[0].insn_seen[g_loop_head_slot[loop]]) continue;
    g_loop_entered[kind][loop]++;
    uint32_t count = g_run[0].loop_count[loop];
    if (count == 0) g_loop_zero[kind][loop]++;
    else if (count == 1) g_loop_one[kind][loop]++;
    else g_loop_many[kind][loop]++;
  }
}

static int coverage_failure(unsigned long long min_edge_states,
                            unsigned *insns_out, unsigned *edges_out,
                            unsigned long long *rarest_out)
{
  int failures = 0;
  unsigned seen = 0;
  unsigned edges = 0;
  unsigned long long rarest = ~0ull;
  for (int slot = 0; slot < CASE_INSN_COUNT; slot++) {
    if (g_insn_states[KIND_GENERATED][slot]) {
      seen++;
      continue;
    }
    printf("uncovered instruction %06" PRIX32 " (generated states: 0, "
           "directed: %llu)\n", case_insns[slot],
           g_insn_states[KIND_DIRECTED][slot]);
    failures = 1;
  }
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
    unsigned long long generated = g_edge_states[KIND_GENERATED][edge];
    printf("edge %06" PRIX32 " -> %06" PRIX32 " generated=%llu (focused=%llu) "
           "directed=%llu\n", case_edges[edge].from, case_edges[edge].to,
           generated, g_edge_focused[edge],
           g_edge_states[KIND_DIRECTED][edge]);
    if (generated < rarest) rarest = generated;
    if (generated >= min_edge_states) {
      edges++;
      continue;
    }
    printf("uncovered edge %06" PRIX32 " -> %06" PRIX32 ": %llu generated "
           "states, minimum %llu\n", case_edges[edge].from, case_edges[edge].to,
           generated, min_edge_states);
    failures = 1;
  }
  for (int loop = 0; loop < CASE_LOOP_COUNT; loop++) {
    printf("loop %06" PRIX32 " back %06" PRIX32 " generated entered=%llu "
           "zero=%llu one=%llu many=%llu directed entered=%llu%s%s\n",
           case_loops[loop].head, case_loops[loop].back,
           g_loop_entered[KIND_GENERATED][loop], g_loop_zero[KIND_GENERATED][loop],
           g_loop_one[KIND_GENERATED][loop], g_loop_many[KIND_GENERATED][loop],
           g_loop_entered[KIND_DIRECTED][loop],
           case_loop_proven_zero[loop] ? " zero=impossible(proven)" : "",
           case_loop_proven_one[loop] ? " one=impossible(proven)" : "");
    if (g_loop_entered[KIND_GENERATED][loop] == 0) {
      printf("uncovered loop %06" PRIX32 ": never entered\n",
             case_loops[loop].head);
      failures = 1;
    }
    if (!case_loop_proven_zero[loop] && g_loop_zero[KIND_GENERATED][loop] == 0) {
      printf("uncovered loop %06" PRIX32 ": no zero-iteration state\n",
             case_loops[loop].head);
      failures = 1;
    }
    if (!case_loop_proven_one[loop] && g_loop_one[KIND_GENERATED][loop] == 0) {
      printf("uncovered loop %06" PRIX32 ": no one-iteration state\n",
             case_loops[loop].head);
      failures = 1;
    }
    if (g_loop_many[KIND_GENERATED][loop] == 0) {
      printf("uncovered loop %06" PRIX32 ": no many-iteration state\n",
             case_loops[loop].head);
      failures = 1;
    }
  }
  printf("coverage insns=%u/%d edges=%u/%d min_edge_states=%llu "
         "rarest_edge_states=%llu (generated states only)\n", seen,
         CASE_INSN_COUNT, edges, CASE_EDGE_COUNT, min_edge_states,
         CASE_EDGE_COUNT ? rarest : 0ull);
  *insns_out = seen;
  *edges_out = edges;
  *rarest_out = CASE_EDGE_COUNT ? rarest : 0ull;
  return failures;
}

static void check_cpu_layout(void)
{
  size_t end = 0;
  size_t largest = 1;
  for (int index = 0; index < CPU_FIELD_COUNT; index++) {
    const struct cpu_field *field = &cpu_fields[index];
    size_t align = field->element;
    size_t expected = (end + align - 1u) / align * align;
    if (field->offset != expected)
      die("struct cpu has a field the generated comparison table does not "
          "list");
    end = field->offset + field->size;
    if (align > largest) largest = align;
  }
  if (sizeof(struct cpu) != (end + largest - 1u) / largest * largest)
    die("struct cpu is larger than the generated comparison table");
}

static void build_tables(void)
{
  g_sync_slot = calloc(CASE_INSN_COUNT ? CASE_INSN_COUNT : 1, 1);
  g_edge_head = malloc((CASE_INSN_COUNT ? CASE_INSN_COUNT : 1)
                       * sizeof *g_edge_head);
  g_edge_next = malloc((CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1)
                       * sizeof *g_edge_next);
  g_edge_loop = malloc((CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1)
                       * sizeof *g_edge_loop);
  g_loop_head_slot = malloc((CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1)
                            * sizeof *g_loop_head_slot);
  if (g_sync_slot == NULL || g_edge_head == NULL || g_edge_next == NULL
      || g_edge_loop == NULL || g_loop_head_slot == NULL)
    die("out of memory for the static tables");
  for (int slot = 0; slot < CASE_INSN_COUNT; slot++)
    g_edge_head[slot] = -1;
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
    int slot = find_slot(case_edges[edge].from);
    if (slot < 0) die("an edge starts at an instruction not in case_insns");
    g_edge_next[edge] = g_edge_head[slot];
    g_edge_head[slot] = edge;
    g_edge_loop[edge] = -1;
  }
  for (int index = 0; index < CASE_SYNC_COUNT; index++) {
    int slot = find_slot(case_syncs[index]);
    if (slot < 0) die("a sync point is not an instruction");
    g_sync_slot[slot] = 1;
  }
  for (int loop = 0; loop < CASE_LOOP_COUNT; loop++) {
    int head = find_slot(case_loops[loop].head);
    if (head < 0) die("a loop head is not an instruction");
    g_loop_head_slot[loop] = head;
    for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
      if (case_edges[edge].from == case_loops[loop].back
          && case_edges[edge].to == case_loops[loop].head) {
        g_edge_loop[edge] = loop;
        break;
      }
    }
  }
}

static void init_salt(void)
{
  uint64_t state = splitmix64(g_seed ^ 0xA5A5A5A5A5A5A5A5ull);
  uint64_t state2 = splitmix64(g_seed ^ 0x5A5A5A5A5A5A5A5Aull);
  for (uint32_t offset = 0; offset < 0x10000u; offset++) {
    g_salt[offset] = splitmix64(state + offset) | 1u;
    g_salt2[offset] = splitmix64(state2 + offset) | 1u;
  }
}

static unsigned long long parse_number(const char *text)
{
  char *end = NULL;
  unsigned long long value = strtoull(text, &end, 0);
  if (end == text || *end != '\0') die("invalid numeric argument");
  return value;
}

/* The seed arrives on stdin, never in argv: a command line is readable by
   every process on the machine (review 0006 MF4). */
static uint64_t read_seed(const char *mode)
{
  if (strcmp(mode, "stdin") == 0)
    g_seed_hidden = 0;
  else if (strcmp(mode, "stdin-hidden") == 0)
    g_seed_hidden = 1;
  else
    die("the seed argument must be stdin or stdin-hidden");
  char line[64];
  if (!fgets(line, sizeof line, stdin)) die("no seed on stdin");
  line[strcspn(line, "\n")] = '\0';
  return parse_number(line);
}

static void allocate_runs(void)
{
  for (int side = 0; side < 2; side++) {
    g_run[side].insn_seen = calloc(CASE_INSN_COUNT ? CASE_INSN_COUNT : 1, 1);
    g_run[side].edge_seen = calloc(CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1, 1);
    g_run[side].loop_count =
        calloc(CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1, sizeof(uint32_t));
    if (g_run[side].insn_seen == NULL || g_run[side].edge_seen == NULL
        || g_run[side].loop_count == NULL)
      die("out of memory for the coverage tables");
  }
}

void __sanitizer_cov_trace_pc_guard_init(uint32_t *start, uint32_t *stop)
{
  (void)start;
  (void)stop;
}

void __sanitizer_cov_trace_pc_guard(uint32_t *guard)
{
  (void)guard;
  if (g_side != 1) return;
  if (++g_candidate_blocks > CANDIDATE_BLOCK_BUDGET)
    siglongjmp(g_jmp, JMP_BUDGET);
}

static const char *invalid_names[INVALID_REASONS] = {
  "none", "faults", "traps", "budget", "left", "other", "timeout",
  "perturbed_faults",
};

static unsigned long long g_invalid_counts[INVALID_REASONS];

static int report_comparison_failure(const struct failure *failure, int kind,
                                     long line)
{
  print_failure(failure, kind);
  char reason[64];
  format_reason(failure, reason, sizeof reason);
  if (kind == KIND_DIRECTED)
    printf("RESULT FAIL status=FAIL reason=%s line=%ld\n", reason, line);
  else
    printf("RESULT FAIL status=FAIL reason=%s\n", reason);
  return 1;
}

int main(int argc, char **argv)
{
  if (argc != 6) {
    fprintf(stderr, "usage: %s ROM stdin|stdin-hidden STATES DIRECTED_VARIANTS "
            "MIN_EDGE_STATES\n", argv[0]);
    return 2;
  }
  if (!bus_load_rom(argv[1])) {
    fprintf(stderr, "harness: cannot read %s\n", argv[1]);
    return 2;
  }
  g_seed = read_seed(argv[2]);
  long states = strtol(argv[3], NULL, 10);
  long directed_variants = strtol(argv[4], NULL, 10);
  unsigned long long min_edge_states = parse_number(argv[5]);
  if (states < 1 || directed_variants < 0 || min_edge_states < 1)
    die("invalid state or limit argument");

  signal(SIGALRM, alarm_handler);
  check_cpu_layout();
  build_tables();
  allocate_runs();
  init_salt();

  unsigned long long valid[KINDS] = { 0, 0 };
  unsigned long long invalid = 0;
  unsigned long long boundary_states = 0;
  unsigned long long perturbed_states = 0;
  unsigned long long repaired_states = 0;
  struct failure failure;

  for (long line = 0; line < DIRECTED_STATE_COUNT; line++) {
    long got = 0;
    long attempts = 0;
    while (got < directed_variants
           && attempts < directed_variants * DIRECTED_ATTEMPT_FACTOR) {
      uint64_t token = DIRECTED_TAG | ((uint64_t)(unsigned)line << 32)
                       | (uint64_t)(unsigned)attempts;
      attempts++;
      memset(&failure, 0, sizeof failure);
      int outcome = run_one(token, KIND_DIRECTED, &failure);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_DIRECTED, line);
      if (outcome == 0) {
        invalid++;
        g_invalid_counts[g_invalid_reason]++;
        continue;
      }
      valid[KIND_DIRECTED]++;
      got++;
      commit_coverage(KIND_DIRECTED, token);
    }
    if (got == 0 && directed_variants > 0) {
      printf("directed state line %ld never produced a valid state\n", line);
      printf("RESULT FAIL status=FAIL reason=directed_state_invalid\n");
      return 1;
    }
  }

  long random_valid = 0;
  long attempts = 0;
  long max_attempts = states * MAX_ATTEMPT_FACTOR;
  while (random_valid < states && attempts < max_attempts) {
    uint64_t token = (uint64_t)(unsigned long)attempts;
    attempts++;
    memset(&failure, 0, sizeof failure);
    int outcome = run_one(token, KIND_GENERATED, &failure);
    if (outcome < 0)
      return report_comparison_failure(&failure, KIND_GENERATED, -1);
    if (outcome == 0) {
      invalid++;
      g_invalid_counts[g_invalid_reason]++;
      continue;
    }
    valid[KIND_GENERATED]++;
    random_valid++;
    if (g_state_boundary) boundary_states++;
    if (g_state_perturbed) perturbed_states++;
    if (g_state_repairs) repaired_states++;
    commit_coverage(KIND_GENERATED, token);
  }

  unsigned long long focused_valid = 0;
  long focus_attempts = 0;
  long focus_budget = states / 2 + 1000;
  for (int edge = 0; edge < CASE_EDGE_COUNT && random_valid >= states; edge++) {
    long tries = 0;
    long cap = (long)min_edge_states * FOCUS_ATTEMPT_FACTOR;
    while (g_edge_states[KIND_GENERATED][edge] < min_edge_states
           && g_edge_parent_count[edge] > 0 && tries < cap
           && focus_attempts < focus_budget) {
      uint64_t parent = g_edge_parent[edge][tries % g_edge_parent_count[edge]];
      uint64_t token = FOCUS_TAG | (parent << 24)
                       | ((uint64_t)focus_attempts & 0xFFFFFFu);
      tries++;
      focus_attempts++;
      memset(&failure, 0, sizeof failure);
      int outcome = run_one(token, KIND_FOCUSED, &failure);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_FOCUSED, -1);
      if (outcome == 0) {
        invalid++;
        g_invalid_counts[g_invalid_reason]++;
        continue;
      }
      focused_valid++;
      commit_coverage(KIND_FOCUSED, token);
    }
  }

  printf("states generated_valid=%llu directed_valid=%llu invalid=%llu "
         "attempts=%ld (", valid[KIND_GENERATED], valid[KIND_DIRECTED],
         invalid, attempts);
  for (int reason = 1; reason < INVALID_REASONS; reason++)
    printf("%s%s=%llu", reason == 1 ? "" : " ", invalid_names[reason],
           g_invalid_counts[reason]);
  printf(")\n");
  printf("generated: boundary=%llu perturbed_at_sync=%llu pointer_repaired=%llu "
         "pool=%d focused=%llu focus_attempts=%ld\n", boundary_states,
         perturbed_states, repaired_states, CASE_POOL_COUNT, focused_valid,
         focus_attempts);
  if (random_valid < states) {
    printf("only %ld valid generated states after %ld attempts (cap %d per "
           "wanted state)\n", random_valid, attempts, MAX_ATTEMPT_FACTOR);
    printf("RESULT FAIL status=FAIL reason=not_enough_valid_states\n");
    return 1;
  }

  unsigned seen = 0;
  unsigned edges = 0;
  unsigned long long rarest = 0;
  if (coverage_failure(min_edge_states, &seen, &edges, &rarest)) {
    printf("RESULT FAIL status=FAIL reason=coverage\n");
    return 1;
  }

  printf("RESULT PASS status=PASS valid=%llu focused=%llu directed=%llu invalid=%llu "
         "insns=%u insns_total=%d edges=%u edges_total=%d loops=%d "
         "rarest_edge=%llu min_edge=%llu max_lump=%" PRId64
         " max_lump_from=%06" PRIX32 " max_lump_to=%06" PRIX32 "\n",
         valid[KIND_GENERATED], focused_valid, valid[KIND_DIRECTED], invalid, seen,
         CASE_INSN_COUNT, edges, CASE_EDGE_COUNT, CASE_LOOP_COUNT, rarest,
         min_edge_states, g_max_lump, g_max_lump_from, g_max_lump_to);
  return 0;
}
