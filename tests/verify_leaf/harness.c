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
#ifndef CASE_COVERAGE_ONLY
#define CASE_COVERAGE_ONLY 0
#endif

#define SYNC_CAP (1u << 20)
#define INSN_BUDGET 4000000
#define LUMP_LIMIT 1120
#define MAX_ATTEMPT_FACTOR 8
#define DIRECTED_ATTEMPT_FACTOR 8
#define TOOL_DIRECTED_ATTEMPTS 8
#define INFEASIBLE_LINES_SHOWN 20
#define READ_LOG_CAP 4096
#define MAX_REPAIRS 8
#define ACCESS_LOG_CAP 256
/* MF1 (review 0009 m2): one generated state in ALIAS_SHARE moves one memory
   operand of the original so that its bytes overlap another's, through the
   base register that forms it or through the RAM value that indexes it.
   Independent random registers almost never alias. A state counts as aliased
   only when the re-run original takes the same number of accesses and the
   two chosen ones overlap. It cannot move an absolute operand, an index held
   in a data register, an index whose +1 moves the operand by other than 1, 2
   or 4 bytes, an access outside work RAM, or the 257th access onwards. */
#define ALIAS_SHARE 4u
#define ALIAS_ATTEMPTS 6
#define MUTATION_ROUNDS 3
#define PARENTS_PER_EDGE 8
#define FOCUS_ATTEMPT_FACTOR 64
#define MIN_EDGE_ROOTS 4
#define TRACE_STEP_CAP (1u << 21)
#define TRACE_EVENT_CAP (1u << 20)
#define ALIGN_ROUNDS 16
#define INTERRUPT_FRAME_BYTES 32
/* Every per-state bound that decides what is compared counts work
   (instructions, sync points, perturbation steps), so a result does not
   depend on machine load. The alarm is only a guard against a hang the
   counts cannot see (a candidate looping in C without a sync point); it
   fails the run, and an honest state stays far below it even under ASan. */
#define STATE_ALARM_SECONDS 60
/* A perturbed sync point rewrites every address the probe read, so a
   state's perturbation work is sync points times read addresses. Past this
   many steps a state's later sync points are no longer perturbed, on both
   sides alike, and the state is still compared but counts as cut short. A
   caller value line or a writer line far above the counter cap is what
   reaches it. */
#define PERTURB_WORK_BUDGET (1ull << 24)
/* Perturbation is the only check of contract rule 7. An ordinary (capped)
   state cut short, by the budget or by a read set past READ_LOG_CAP, is
   tolerated up to one in this many; an uncapped writer or counter line has
   no such share, because it is the only state that runs its long count. */
#define PERTURB_TRUNCATED_SHARE 8u
#define COUNTER_LINE_ATTEMPTS 32
#define CANDIDATE_BLOCK_BUDGET 4000000
#define DIVIDE_SEED_SHARE 8u
#define DIVIDE_SEED_TRIES 6
#define NO_RETURN_SHOWN 10

enum {
  JMP_FAULT = 1,
  JMP_TRAP,
  JMP_BUDGET,
  JMP_LEFT,
  JMP_EXIT,
  JMP_CAPTURE,
  JMP_ALARM,
};

enum {
  EXIT_RETURN = 0,
  EXIT_JUMP = 1,
  EXIT_FALL = 2,
  EXIT_COMPUTED = 3,
  EXIT_DIVIDE = 4,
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
  INVALID_NO_RETURN,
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
  FAIL_ORIGINAL_TIMEOUT,
  FAIL_LEFT_FUNCTION,
  FAIL_EXTRA_READ,
  FAIL_EXIT_KIND,
  FAIL_EXIT_TARGET,
};

enum { KIND_GENERATED = 0, KIND_DIRECTED = 1, KINDS = 2, KIND_FOCUSED = 2 };

enum {
  ADDR_MUTATED = 1,
  ADDR_REPAIRED = 2,
  ADDR_DIRECTED = 4,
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
  uint64_t perturb_work;
  int perturb_truncated;
  int fault_kind;
  uint32_t fault_addr;
  uint32_t trap_pc;
  uint32_t left_pc;
  int exit_kind;
  uint32_t exit_target;
  uint32_t exit_site;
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

struct access_entry {
  uint32_t addr;
  uint8_t size;
  uint8_t write;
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
static int *g_loop_back_edge;
static int *g_divide_slot;

static uint8_t g_divide_reached[CASE_DIVIDE_COUNT ? CASE_DIVIDE_COUNT : 1];
static uint16_t g_divide_value[CASE_DIVIDE_COUNT ? CASE_DIVIDE_COUNT : 1];
static unsigned long long
    g_divide_zero_states[CASE_DIVIDE_COUNT ? CASE_DIVIDE_COUNT : 1];
static unsigned long long g_divide_seeded_states;
static int g_state_divide_seeded;

/* Brent's cycle finder over the original's back edges: the snapshot taken
   at the 1st, 2nd, 4th, ... traversal is compared with every later one. */
static uint64_t g_cycle_steps;
static uint64_t g_cycle_mark;
static uint32_t g_cycle_head;
static struct cpu g_cycle_cpu;
static uint64_t g_cycle_hash;
static uint64_t g_cycle_hash2;
static uint8_t g_cycle_ram[0x10000];
static uint32_t g_no_return_pc;
static uint64_t g_no_return_steps;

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
static int g_in_wide_write;
static struct access_entry g_access[ACCESS_LOG_CAP];
static int g_access_count;
static int g_state_aliased;
static struct read_entry g_reads[READ_LOG_CAP];
static int g_read_count;
static int g_read_overflow;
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
static int g_perturb_overflow;

static int g_state_boundary;
static int g_state_perturbed;
static int g_state_repairs;
static int g_state_mutation_rounds;

static unsigned int g_exit_kinds_seen;
static unsigned long long g_exit_states;
static unsigned long long
    g_jump_target_seen[CASE_JUMP_TARGET_COUNT ? CASE_JUMP_TARGET_COUNT : 1];
static unsigned long long g_outside_target_states;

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
static int g_proof_contradicted;
static int g_original_timed_out;
enum { CASE_COUNTER_TOOL_SHIFT = 8 };
static int g_state_capped;
static unsigned long long g_counter_capped[CASE_COUNTER_COUNT ? CASE_COUNTER_COUNT : 1];
static unsigned long long g_counter_tool_capped[CASE_COUNTER_COUNT ? CASE_COUNTER_COUNT : 1];
static unsigned long long g_divide_proven_hits[CASE_DIVIDE_COUNT ? CASE_DIVIDE_COUNT : 1];
static unsigned long long g_perturbed_compared;
static unsigned long long g_perturbed_truncated;

static uint64_t g_edge_parent[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1][PARENTS_PER_EDGE];
static unsigned g_edge_parent_count[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];
static uint64_t g_edge_writer_parent[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1][PARENTS_PER_EDGE];
static unsigned g_edge_writer_parent_count[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];
/* The independent samples behind an edge's states: a generated state is its
   own root, a focused state's root is its parent; [1] holds writer lines. */
static uint64_t g_edge_root[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1][2][MIN_EDGE_ROOTS];
static unsigned g_edge_root_count[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1][2];
static unsigned g_min_edge_roots = MIN_EDGE_ROOTS;
static unsigned long long g_edge_focused[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1];

static uint32_t g_original_read_serial[0x10000];
static uint32_t g_run_serial;
static uint32_t g_mark_serial[0x10000];
static uint32_t g_mark_generation;

#define DIRECTED_TAG 0xD000000000000000ull
#define INDEX_DIRECTED_TAG 0xC000000000000000ull
#define FOCUS_TAG 0xE000000000000000ull
/* A focused state whose parent is a writer's directed state: the parent's
   64-bit token does not fit, so the token holds its slot in
   g_edge_writer_parent (edge * PARENTS_PER_EDGE + index). */
#define FOCUS_WRITER_TAG 0xF000000000000000ull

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

static void log_access(uint32_t addr, unsigned size, int write)
{
  if (!g_logging || g_side != 0 || g_access_count >= ACCESS_LOG_CAP) return;
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0xE00000u) return;
  g_access[g_access_count].addr = target;
  g_access[g_access_count].size = (uint8_t)size;
  g_access[g_access_count].write = (uint8_t)write;
  g_access_count++;
}

static void log_read(uint32_t addr, uint32_t value, unsigned size)
{
  if (!g_logging || g_side != 0 || g_in_wide_read) return;
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0xE00000u) return;
  uint32_t offset = target & 0xFFFFu;
  if (g_read_stamp[offset] == g_probe_generation) return;
  g_read_stamp[offset] = g_probe_generation;
  if (g_read_count >= READ_LOG_CAP) {
    g_read_overflow = 1;
    return;
  }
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

static void trace_read(uint32_t addr, unsigned size);
static void trace_write(uint32_t addr, unsigned size);

uint8_t rd8(uint32_t addr)
{
  uint8_t value = raw_rd8(addr);
  trace_read(addr, 1);
  track_ram_read(addr, 1);
  log_read(addr, value, 1);
  log_access(addr, 1, 0);
  return value;
}

uint16_t rd16(uint32_t addr)
{
  uint16_t value = raw_rd16(addr);
  trace_read(addr, 2);
  track_ram_read(addr, 2);
  log_read(addr, value, 2);
  if (!g_in_wide_read) log_access(addr, 2, 0);
  return value;
}

uint32_t rd32(uint32_t addr)
{
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  uint32_t value = ((uint32_t)raw_rd16(addr) << 16) | raw_rd16(addr + 2u);
  trace_read(addr, 4);
  track_ram_read(addr, 4);
  log_read(addr, value, 4);
  log_access(addr, 4, 0);
  return value;
}

void wr8(uint32_t addr, uint8_t value)
{
  log_access(addr, 1, 1);
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0x400000u) memory_fault(FAULT_ROM_WRITE, addr);
  if (target >= 0xE00000u) {
    trace_write(addr, 1);
    ram_put(target & 0xFFFFu, value);
    return;
  }
  memory_fault(FAULT_OUTSIDE, addr);
}

void wr16(uint32_t addr, uint16_t value)
{
  if (!g_in_wide_write) log_access(addr, 2, 1);
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  uint32_t target = addr & 0xFFFFFFu;
  if (target < 0x400000u) memory_fault(FAULT_ROM_WRITE, addr);
  if (target >= 0xE00000u) {
    if (!g_in_wide_write) trace_write(addr, 2);
    uint32_t offset = target & 0xFFFFu;
    ram_put(offset, (uint8_t)(value >> 8));
    ram_put((offset + 1u) & 0xFFFFu, (uint8_t)value);
    return;
  }
  memory_fault(FAULT_OUTSIDE, addr);
}

void wr32(uint32_t addr, uint32_t value)
{
  log_access(addr, 4, 1);
  if (addr & 1u) memory_fault(FAULT_ODD, addr);
  if ((addr & 0xFFFFFFu) >= 0xE00000u) trace_write(addr, 4);
  g_in_wide_write = 1;
  wr16(addr, (uint16_t)(value >> 16));
  wr16(addr + 2u, (uint16_t)value);
  g_in_wide_write = 0;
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

static void perturb_at_sync(struct side_run *run, size_t index,
                            uint32_t stack_pointer)
{
  if (!g_perturb_active || index == 0) return;
  uint64_t step = (uint64_t)g_perturb_count + INTERRUPT_FRAME_BYTES;
  if (run->perturb_work + step > PERTURB_WORK_BUDGET) {
    run->perturb_truncated = 1;
    return;
  }
  run->perturb_work += step;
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

static int divide_index(uint32_t site)
{
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++)
    if (case_divides[index].site == site) return index;
  return -1;
}

/* A divide by zero stops the game: m68k_trap reports the site and exits.
   That report is an outside event, the exit of such a state, and a
   candidate must stop with the same one; any other trap is invalid. */
_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  struct side_run *run = &g_run[g_side];
  run->trap_pc = pc;
  if (strcmp(reason, "division by zero") == 0
      && divide_index(pc & 0xFFFFFFu) >= 0) {
    run->exit_kind = EXIT_DIVIDE;
    run->exit_target = pc & 0xFFFFFFu;
    run->exit_site = pc & 0xFFFFFFu;
    siglongjmp(g_jmp, JMP_EXIT);
  }
  siglongjmp(g_jmp, JMP_TRAP);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  (void)c;
  siglongjmp(g_jmp, JMP_TRAP);
}

static int computed_exit_site(uint32_t site)
{
  for (int index = 0; index < CASE_EXIT_COUNT; index++) {
    if (case_exits[index].kind == EXIT_COMPUTED
        && case_exits[index].site == site)
      return 1;
  }
  return 0;
}

static int direct_exit_kind_for(uint32_t site, uint32_t target)
{
  for (int index = 0; index < CASE_EXIT_COUNT; index++) {
    if ((case_exits[index].kind == EXIT_JUMP
         || case_exits[index].kind == EXIT_FALL)
        && case_exits[index].site == site
        && case_exits[index].target == target)
      return case_exits[index].kind;
  }
  for (int index = 0; index < CASE_EXIT_COUNT; index++) {
    if ((case_exits[index].kind == EXIT_JUMP
         || case_exits[index].kind == EXIT_FALL)
        && case_exits[index].target == target)
      return case_exits[index].kind;
  }
  return -1;
}

static void record_original_exit(struct cpu *c, uint32_t target)
{
  struct side_run *run = &g_run[0];
  uint32_t site = c->insn_pc & 0xFFFFFFu;
  int kind = direct_exit_kind_for(site, target & 0xFFFFFFu);
  if (kind < 0)
    die("original tail exit to an address not in the exit table");
  run->exit_kind = kind;
  run->exit_target = target & 0xFFFFFFu;
  run->exit_site = site;
}

_Noreturn void verify_leaf_original_exit(struct cpu *c, uint32_t target)
{
  record_original_exit(c, target);
  siglongjmp(g_jmp, JMP_EXIT);
}

_Noreturn void m68k_jump(struct cpu *c)
{
  struct side_run *run = &g_run[g_side];
  run->left_pc = c->pc;
  uint32_t target = c->pc & 0xFFFFFFu;
  uint32_t site = c->jump_from & 0xFFFFFFu;
  if (computed_exit_site(site)) {
    run->exit_kind = EXIT_COMPUTED;
    run->exit_target = target;
    run->exit_site = site;
    siglongjmp(g_jmp, JMP_EXIT);
  }
  if (g_side == 1) {
    int kind = direct_exit_kind_for(site, target);
    if (kind >= 0) {
      run->exit_kind = kind;
      run->exit_target = target;
      run->exit_site = site;
      siglongjmp(g_jmp, JMP_EXIT);
    }
  }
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
  perturb_at_sync(run, run->count - 1u, c->a[7]);
}

int m68k_sync(struct cpu *c, uint32_t pc)
{
  if (g_side != 1) die("m68k_sync called on the original side");
  append_sync(1, c, pc);
  return 0;
}

static int record_transition(struct side_run *run, int from_slot,
                             int to_slot)
{
  uint32_t target = case_insns[to_slot];
  int found = 0;
  int back = 0;
  for (int edge = g_edge_head[from_slot]; edge >= 0;
       edge = g_edge_next[edge]) {
    if (case_edges[edge].to != target) continue;
    run->edge_seen[edge] = 1;
    if (g_edge_loop[edge] >= 0) {
      run->loop_count[g_edge_loop[edge]]++;
      back = 1;
    }
    found = 1;
  }
  if (!found) {
    run->left_pc = case_insns[from_slot];
    siglongjmp(g_jmp, JMP_LEFT);
  }
  return back;
}

/* Time is left out: in the original it only counts and never steers. */
static void cycle_view(struct cpu *out, const struct cpu *in)
{
  memset(out, 0, sizeof *out);
  memcpy(out->d, in->d, sizeof out->d);
  memcpy(out->a, in->a, sizeof out->a);
  out->pc = in->pc;
  out->usp = in->usp;
  out->x = in->x;
  out->n = in->n;
  out->z = in->z;
  out->v = in->v;
  out->c = in->c;
  out->imask = in->imask;
  out->s = in->s;
  out->irq = in->irq;
  out->jump_from = in->jump_from;
  out->jump_kind = in->jump_kind;
}

/* Without perturbation the original reads only ROM and RAM, so a loop head
   reached twice with the same registers, flags and RAM repeats forever. */
static void check_cycle(const struct cpu *c, uint32_t head)
{
  if (g_perturb_active) return;
  struct cpu now;
  cycle_view(&now, c);
  if (g_cycle_steps > 0 && head == g_cycle_head
      && g_ram_hash == g_cycle_hash && g_ram_hash2 == g_cycle_hash2
      && memcmp(&now, &g_cycle_cpu, sizeof now) == 0
      && memcmp(ram, g_cycle_ram, sizeof g_cycle_ram) == 0) {
    g_no_return_pc = head;
    g_no_return_steps = g_cycle_steps;
    g_run[0].budget_kind = 3;
    siglongjmp(g_jmp, JMP_BUDGET);
  }
  g_cycle_steps++;
  if (g_cycle_steps == g_cycle_mark) {
    g_cycle_head = head;
    g_cycle_cpu = now;
    g_cycle_hash = g_ram_hash;
    g_cycle_hash2 = g_ram_hash2;
    memcpy(g_cycle_ram, ram, sizeof g_cycle_ram);
    g_cycle_mark *= 2;
  }
}

static void trace_transition(void);
static void trace_step(int slot);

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
  if (g_previous_slot >= 0 && record_transition(run, g_previous_slot, slot))
    check_cycle(c, pc);
  trace_transition();
  trace_step(slot);
  g_previous_slot = slot;
  run->insn_seen[slot] = 1;
  int divide = g_divide_slot[slot];
  if (g_logging && divide >= 0 && !g_divide_reached[divide]
      && case_divides[divide].source >= 0) {
    g_divide_reached[divide] = 1;
    g_divide_value[divide] =
        (uint16_t)c->d[case_divides[divide].source];
  }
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

static void apply_directed_table(uint64_t token,
                                 const struct directed_state *states,
                                 unsigned count,
                                 const struct directed_constraint *constraints)
{
  uint32_t line = (uint32_t)((token >> 32) & 0xFFFFu);
  if (line >= count) return;
  const struct directed_state *state = &states[line];
  for (unsigned index = 0; index < state->count; index++) {
    const struct directed_constraint *item =
        &constraints[state->first + index];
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
      /* The whole token picks the form, so that replicas of one writer line
         differ in it: token >> 48 is the same for every line. */
      g_cpu.a[item->reg] = ram_form_bases[splitmix64(token ^ 0x6A09E667ull) % 3u]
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

static void flag_address(uint32_t offset, uint8_t flag);

/* A directed state's own RAM values are what it tests: pointer repair may
   fix the random bytes around them, never them. */
static void mark_directed_table(uint64_t token,
                                const struct directed_state *states,
                                unsigned count,
                                const struct directed_constraint *constraints)
{
  uint32_t line = (uint32_t)((token >> 32) & 0xFFFFu);
  if (line >= count) return;
  const struct directed_state *state = &states[line];
  for (unsigned index = 0; index < state->count; index++) {
    const struct directed_constraint *item =
        &constraints[state->first + index];
    unsigned size = item->kind == DIR_RAM8 ? 1u
                    : item->kind == DIR_RAM16 ? 2u
                    : item->kind == DIR_RAM32 ? 4u : 0u;
    for (unsigned byte = 0; byte < size; byte++)
      flag_address(item->reg + byte, ADDR_DIRECTED);
  }
}

static void mark_directed_bytes(uint64_t token)
{
  if ((token & 0xFF00000000000000ull) == DIRECTED_TAG)
    mark_directed_table(token, directed_states, DIRECTED_STATE_COUNT,
                        directed_constraints);
  else if ((token & 0xFF00000000000000ull) == INDEX_DIRECTED_TAG)
    mark_directed_table(token, index_directed_states,
                        INDEX_DIRECTED_STATE_COUNT,
                        index_directed_constraints);
}

static void apply_directed(uint64_t token)
{
  apply_directed_table(token, directed_states, DIRECTED_STATE_COUNT,
                       directed_constraints);
}

static void apply_index_directed(uint64_t token)
{
  apply_directed_table(token, index_directed_states,
                       INDEX_DIRECTED_STATE_COUNT,
                       index_directed_constraints);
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
  else if ((token & 0xFF00000000000000ull) == INDEX_DIRECTED_TAG)
    apply_index_directed(token);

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
  run->perturb_work = 0;
  run->perturb_truncated = 0;
  run->fault_kind = FAULT_NONE;
  run->fault_addr = 0;
  run->trap_pc = 0;
  run->left_pc = 0;
  run->exit_kind = EXIT_RETURN;
  run->exit_target = 0;
  run->exit_site = 0;
  run->budget_kind = 0;
  run->extra_read = 0;
  if (side == 0) {
    g_cycle_steps = 0;
    g_cycle_mark = 1;
  }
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

static int valid_original_code(int code)
{
  return code == 0 || code == JMP_EXIT;
}

static int invalid_from_jump(int code)
{
  switch (code) {
  case JMP_FAULT: return INVALID_FAULT;
  case JMP_TRAP: return INVALID_TRAP;
  case JMP_BUDGET:
    return g_run[0].budget_kind == 3 ? INVALID_NO_RETURN : INVALID_BUDGET;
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
  if (code == JMP_ALARM) g_original_timed_out = 1;
  return code;
}

static int probe_original(void)
{
  g_logging = 1;
  g_in_wide_read = 0;
  g_in_wide_write = 0;
  g_read_count = 0;
  g_read_overflow = 0;
  g_access_count = 0;
  g_probe_generation++;
  memset(g_divide_reached, 0, sizeof g_divide_reached);
  int saved_perturb = g_perturb_active;
  g_perturb_active = 0;
  int code = run_original_side();
  g_perturb_active = saved_perturb;
  g_logging = 0;
  g_probe_fault_addr = g_run[0].fault_addr;
  g_probe_fault_kind = g_run[0].fault_kind;
  return code;
}

static int read_is_directed(const struct read_entry *read)
{
  for (unsigned byte = 0; byte < read->size; byte++)
    if (g_addr_flags[(read->addr + byte) & 0xFFFFu] & ADDR_DIRECTED) return 1;
  return 0;
}

static int repair_pointer(uint32_t fault_addr, uint64_t *rng)
{
  for (int index = g_read_count - 1; index >= 0; index--) {
    const struct read_entry *read = &g_reads[index];
    if (read->size == 1) continue;
    if (g_addr_flags[read->addr] & ADDR_REPAIRED) continue;
    if (read_is_directed(read)) continue;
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
  uint64_t field = (token >> 24) & 0xFFFFFFFFull;
  if ((token & 0xFF00000000000000ull) != FOCUS_WRITER_TAG) return field;
  return g_edge_writer_parent[field / PARENTS_PER_EDGE][field % PARENTS_PER_EDGE];
}

static int focus_parent_is_writer(uint64_t token)
{
  return (token & 0xFF00000000000000ull) == FOCUS_WRITER_TAG;
}

static int is_writer_token(uint64_t token)
{
  return (token & 0xFF00000000000000ull) == DIRECTED_TAG
         && (long)((token >> 32) & 0xFFFFFFu) < DIRECTED_WRITER_STATE_COUNT;
}

static int prepare_state(uint64_t token, int kind);
static void choose_state_flags(uint64_t token, int kind);

struct trace_event {
  uint32_t step;
  uint32_t addr;
  uint16_t slot;
  uint8_t size;
  uint8_t from_start;
};

struct pin_byte {
  uint32_t event;
  uint16_t slot;
  uint8_t offset;
  uint8_t value;
};

/* What a focused state keeps of its parent: the register bytes and flags
   the parent's branch conditions read up to the edge, and the RAM bytes
   they read, by their place in the sequence of reads (an address register
   that only reaches the byte is drawn again, and the byte follows it). */
struct focus_pins {
  int state;
  uint64_t regs;
  uint8_t flags;
  struct cpu cpu;
  unsigned count;
  struct pin_byte *bytes;
};

enum { TRACE_OFF = 0, TRACE_FULL, TRACE_READS };

static int g_tracing;
static uint16_t *g_trace_slot;
static uint32_t g_trace_steps;
static struct trace_event *g_trace_reads;
static uint32_t g_trace_read_count;
static uint32_t g_trace_read_limit;
static struct trace_event *g_trace_writes;
static uint32_t g_trace_write_count;
static uint8_t *g_trace_pinned;
static int g_trace_overflow;
static int g_trace_edge = -1;
static int64_t g_trace_edge_step;
static uint32_t g_write_stamp[0x10000];
static uint32_t g_trace_serial;
static uint8_t g_pin_value[0x10000];
static struct focus_pins g_pins[CASE_EDGE_COUNT ? CASE_EDGE_COUNT : 1]
                               [2 * PARENTS_PER_EDGE];
static struct focus_pins *g_focus_pins;
static unsigned long long g_focus_parents_usable;
static unsigned long long g_focus_parents_unusable;
static unsigned long long g_focus_pinned_reg_bytes;
static unsigned long long g_focus_pinned_ram_bytes;

static void allocate_trace(void)
{
  g_trace_slot = malloc(TRACE_STEP_CAP * sizeof *g_trace_slot);
  g_trace_reads = malloc(TRACE_EVENT_CAP * sizeof *g_trace_reads);
  g_trace_writes = malloc(TRACE_EVENT_CAP * sizeof *g_trace_writes);
  g_trace_pinned = malloc(TRACE_EVENT_CAP);
  if (!g_trace_slot || !g_trace_reads || !g_trace_writes || !g_trace_pinned)
    die("out of memory for the focus trace");
}

static void trace_read(uint32_t addr, unsigned size)
{
  if (g_tracing == TRACE_OFF || g_side != 0) return;
  if (g_trace_read_count >= g_trace_read_limit) return;
  if (g_trace_read_count >= TRACE_EVENT_CAP) {
    g_trace_overflow = 1;
    return;
  }
  uint32_t target = addr & 0xFFFFFFu;
  uint8_t from_start = 0;
  if (target >= 0xE00000u)
    for (unsigned index = 0; index < size; index++)
      if (g_write_stamp[(target + index) & 0xFFFFu] != g_trace_serial)
        from_start |= (uint8_t)(1u << index);
  g_trace_reads[g_trace_read_count++] = (struct trace_event){
      g_trace_steps ? g_trace_steps - 1u : 0u, target, (uint16_t)g_previous_slot,
      (uint8_t)size, from_start};
}

static void trace_write(uint32_t addr, unsigned size)
{
  if (g_tracing == TRACE_OFF || g_side != 0) return;
  uint32_t target = addr & 0xFFFFFFu;
  for (unsigned index = 0; index < size; index++)
    g_write_stamp[(target + index) & 0xFFFFu] = g_trace_serial;
  if (g_tracing != TRACE_FULL) return;
  if (g_trace_write_count >= TRACE_EVENT_CAP) {
    g_trace_overflow = 1;
    return;
  }
  g_trace_writes[g_trace_write_count++] = (struct trace_event){
      g_trace_steps ? g_trace_steps - 1u : 0u, target, (uint16_t)g_previous_slot,
      (uint8_t)size, 0};
}

static void trace_step(int slot)
{
  if (g_tracing != TRACE_FULL) return;
  if (g_trace_steps >= TRACE_STEP_CAP) {
    g_trace_overflow = 1;
    g_tracing = TRACE_OFF;
    return;
  }
  g_trace_slot[g_trace_steps++] = (uint16_t)slot;
}

/* Once the edge is taken the rest of the run decides nothing about it. */
static void trace_transition(void)
{
  if (g_tracing != TRACE_FULL || g_trace_edge < 0 || g_trace_edge_step >= 0)
    return;
  if (!g_run[0].edge_seen[g_trace_edge]) return;
  g_trace_edge_step = (int64_t)g_trace_steps - 1;
  g_tracing = TRACE_OFF;
}

static void start_trace(int mode, uint32_t read_limit)
{
  g_tracing = mode;
  g_trace_steps = 0;
  g_trace_read_count = 0;
  g_trace_write_count = 0;
  g_trace_read_limit = read_limit;
  g_trace_overflow = 0;
  g_trace_edge_step = -1;
  g_trace_serial++;
}

static int flow_selected(uint8_t selector, uint8_t expected, uint32_t first,
                         uint32_t count, uint32_t *from, uint32_t *to)
{
  if (selector == 0 || count == 0) return 0;
  if (selector != 0xFFu && expected == count && selector <= count) {
    *from = first + selector - 1u;
    *to = *from + 1u;
  } else {
    *from = first;
    *to = first + count;
  }
  return 1;
}

static int writes_needed(const struct flow_group *group,
                         const struct flow_insn *flow, uint32_t first,
                         uint32_t count, uint32_t generation)
{
  uint32_t from, to;
  if (!flow_selected(group->writes, flow->writes, first, count, &from, &to))
    return 0;
  for (uint32_t event = from; event < to; event++)
    for (unsigned byte = 0; byte < g_trace_writes[event].size; byte++)
      if (g_mark_serial[(g_trace_writes[event].addr + byte) & 0xFFFFu]
          == generation)
        return 1;
  return 0;
}

static void add_pin(struct focus_pins *pins, unsigned *capacity,
                    uint32_t event, unsigned offset, uint8_t value)
{
  if (g_trace_pinned[event] & (1u << offset)) return;
  g_trace_pinned[event] |= (uint8_t)(1u << offset);
  if (pins->count == *capacity) {
    *capacity = *capacity ? *capacity * 2u : 64u;
    pins->bytes = realloc(pins->bytes, *capacity * sizeof *pins->bytes);
    if (pins->bytes == NULL) die("out of memory for focus pins");
  }
  pins->bytes[pins->count++] = (struct pin_byte){
      event, g_trace_reads[event].slot, (uint8_t)offset, value};
}

/* The backward slice of the parent's run from the edge: every branch
   condition (a Bcc, a DBcc's counter, a computed jump, a divisor, CHK) on
   the way to the edge needs the locations it reads, an instruction that
   defines a needed location needs what it was computed from, and a needed
   byte that no earlier write defined was read from the start state.  A
   byte read from ROM is fixed by its address, so that address's registers
   are needed instead. */
static void slice_parent(struct focus_pins *pins)
{
  uint64_t regs = 0;
  uint8_t flags = 0;
  uint32_t generation = ++g_mark_generation;
  unsigned capacity = 0;
  memset(g_trace_pinned, 0, g_trace_read_count);
  int64_t read_index = (int64_t)g_trace_read_count - 1;
  int64_t write_index = (int64_t)g_trace_write_count - 1;
  uint8_t active[256];
  for (int64_t step = g_trace_edge_step; step >= 0; step--) {
    const struct flow_insn *flow = &case_flow[g_trace_slot[step]];
    while (read_index >= 0 && g_trace_reads[read_index].step > (uint32_t)step)
      read_index--;
    uint32_t read_last = (uint32_t)(read_index + 1);
    while (read_index >= 0 && g_trace_reads[read_index].step == (uint32_t)step)
      read_index--;
    uint32_t read_first = (uint32_t)(read_index + 1);
    while (write_index >= 0
           && g_trace_writes[write_index].step > (uint32_t)step)
      write_index--;
    uint32_t write_last = (uint32_t)(write_index + 1);
    while (write_index >= 0
           && g_trace_writes[write_index].step == (uint32_t)step)
      write_index--;
    uint32_t write_first = (uint32_t)(write_index + 1);
    uint32_t reads = read_last - read_first;
    uint32_t writes = write_last - write_first;
    unsigned count = flow->count < 256 ? flow->count : 256;
    for (unsigned index = 0; index < count; index++) {
      const struct flow_group *group = &case_flow_groups[flow->first + index];
      active[index] = (group->def_regs & regs) || (group->def_flags & flags)
                      || writes_needed(group, flow, write_first, writes,
                                       generation);
    }
    uint64_t use_regs = 0;
    uint8_t use_flags = 0;
    for (unsigned index = 0; index < count; index++) {
      if (!active[index]) continue;
      const struct flow_group *group = &case_flow_groups[flow->first + index];
      regs &= ~group->def_regs;
      flags &= (uint8_t)~group->def_flags;
      uint32_t from, to;
      if (flow_selected(group->writes, flow->writes, write_first, writes,
                        &from, &to))
        for (uint32_t event = from; event < to; event++)
          for (unsigned byte = 0; byte < g_trace_writes[event].size; byte++)
            g_mark_serial[(g_trace_writes[event].addr + byte) & 0xFFFFu] = 0;
    }
    for (unsigned index = 0; index < count; index++) {
      if (!active[index]) continue;
      const struct flow_group *group = &case_flow_groups[flow->first + index];
      use_regs |= group->use_regs;
      use_flags |= group->use_flags;
      uint32_t from, to;
      if (!flow_selected(group->reads, flow->reads, read_first, reads, &from,
                         &to))
        continue;
      for (uint32_t event = from; event < to; event++) {
        const struct trace_event *read = &g_trace_reads[event];
        if (read->addr < 0xE00000u) {
          use_regs |= flow->address_regs;
          continue;
        }
        for (unsigned byte = 0; byte < read->size; byte++) {
          uint32_t offset = (read->addr + byte) & 0xFFFFu;
          if (read->from_start & (1u << byte))
            add_pin(pins, &capacity, event, byte, g_start_ram[offset]);
          else
            g_mark_serial[offset] = generation;
        }
      }
    }
    regs |= use_regs | flow->cond_regs;
    flags |= use_flags | flow->cond_flags;
  }
  pins->regs = regs;
  pins->flags = flags;
  for (unsigned low = 0, high = pins->count; low + 1u < high; low++, high--) {
    struct pin_byte swap = pins->bytes[low];
    pins->bytes[low] = pins->bytes[high - 1u];
    pins->bytes[high - 1u] = swap;
  }
}

/* A parent that reaches the edge only when perturbed, or whose path to it
   is longer than the trace holds, gives no focused states. */
static struct focus_pins *focus_pins_for(int edge, unsigned pick,
                                         unsigned generated_parents)
{
  int writer = pick >= generated_parents;
  unsigned slot = writer ? PARENTS_PER_EDGE + (pick - generated_parents) : pick;
  struct focus_pins *pins = &g_pins[edge][slot];
  if (pins->state != 0) return pins->state > 0 ? pins : NULL;
  uint64_t parent = writer
      ? g_edge_writer_parent[edge][pick - generated_parents]
      : g_edge_parent[edge][pick];
  choose_state_flags(parent, writer ? KIND_DIRECTED : KIND_GENERATED);
  if (!prepare_state(parent, writer ? KIND_DIRECTED : KIND_GENERATED)) {
    /* A parent is only ever a state that was valid and compared, and its
       preparation is a function of its token alone. */
    die("a focus parent is no longer valid");
  }
  g_trace_edge = edge;
  start_trace(TRACE_FULL, TRACE_EVENT_CAP);
  int code = probe_original();
  g_tracing = TRACE_OFF;
  g_trace_edge = -1;
  if (!valid_original_code(code) || g_trace_overflow
      || g_trace_edge_step < 0) {
    pins->state = -1;
    g_focus_parents_unusable++;
    return NULL;
  }
  pins->cpu = g_start_cpu;
  slice_parent(pins);
  pins->state = 1;
  g_focus_parents_usable++;
  for (int bit = 0; bit < 64; bit++)
    if (pins->regs & (1ull << bit)) g_focus_pinned_reg_bytes++;
  g_focus_pinned_ram_bytes += pins->count;
  return pins;
}



static int alias_wanted(uint64_t token)
{
  return splitmix64(token ^ 0xA11A5EEDull) % ALIAS_SHARE == 0u;
}

static int32_t ram_delta(uint32_t to, uint32_t from)
{
  return (int32_t)(int16_t)(uint16_t)((to - from) & 0xFFFFu);
}

/* The base is the RAM address register nearest the operand: displacements
   are small, and a far register that happens to be in range is a bystander. */
static int alias_by_register(uint32_t moved, uint32_t target)
{
  int best = -1;
  int32_t best_gap = 0x8000;
  for (int reg = 0; reg < 8; reg++) {
    int32_t gap = ram_delta(moved, g_start_cpu.a[reg]);
    if (gap < 0) gap = -gap;
    if ((g_start_cpu.a[reg] & 0xFFFFFFu) >= 0xE00000u && gap < best_gap) {
      best = reg;
      best_gap = gap;
    }
  }
  if (best < 0) return 0;
  g_start_cpu.a[best] += (uint32_t)ram_delta(target, moved);
  return 1;
}

/* An index read from RAM (a queue count, an array position): change it by one,
   see how far the moved operand travels, and solve for the target. */
static int alias_by_index(uint64_t *rng, int moved_index,
                          const struct access_entry *saved, int saved_count,
                          const struct read_entry *reads, int read_count,
                          uint32_t target)
{
  if (read_count == 0) return 0;
  const struct read_entry *read = &reads[rnd_next(rng) % (unsigned)read_count];
  if (read->size == 4 || (g_addr_flags[read->addr] & ADDR_REPAIRED)) return 0;
  uint32_t mask = read->size == 1 ? 0xFFu : 0xFFFFu;
  uint32_t value = start_get_sized(read->addr, read->size);
  start_put_sized(read->addr, (value + 1u) & mask, read->size);
  int code = probe_original();
  int32_t step = 0;
  if (valid_original_code(code) && g_access_count == saved_count)
    step = ram_delta(g_access[moved_index].addr, saved[moved_index].addr);
  start_put_sized(read->addr, value, read->size);
  if (step != 1 && step != 2 && step != 4) return 0;
  int32_t distance = ram_delta(target, saved[moved_index].addr);
  if (distance % step != 0) return 0;
  start_put_sized(read->addr, (value + (uint32_t)(distance / step)) & mask,
                  read->size);
  return 1;
}

static int accesses_overlap(const struct access_entry *a,
                            const struct access_entry *b)
{
  int32_t gap = ram_delta(b->addr, a->addr);
  return gap < (int32_t)a->size && -gap < (int32_t)b->size;
}

static int alias_state(uint64_t token)
{
  static struct access_entry saved[ACCESS_LOG_CAP];
  static struct read_entry reads[READ_LOG_CAP];
  static uint8_t backup_ram[0x10000];
  int saved_count = g_access_count;
  int read_count = g_read_count;
  if (saved_count < 2) return 0;
  memcpy(saved, g_access, (size_t)saved_count * sizeof saved[0]);
  memcpy(reads, g_reads, (size_t)read_count * sizeof reads[0]);
  struct cpu backup_cpu = g_start_cpu;
  memcpy(backup_ram, g_start_ram, sizeof backup_ram);
  uint64_t backup_hash = g_start_hash;
  uint64_t backup_hash2 = g_start_hash2;
  uint64_t rng = splitmix64(g_seed ^ splitmix64(token ^ 0xA11A5ED2ull));
  int writes[ACCESS_LOG_CAP];
  int write_count = 0;
  for (int index = 0; index < saved_count; index++)
    if (saved[index].write) writes[write_count++] = index;
  if (write_count == 0) return 0;
  for (int attempt = 0; attempt < ALIAS_ATTEMPTS; attempt++) {
    /* Two reads that alias change nothing; every pair has a write in it. */
    int store = writes[rnd_next(&rng) % (unsigned)write_count];
    int other = (int)(rnd_next(&rng) % (unsigned)saved_count);
    if (accesses_overlap(&saved[store], &saved[other])) continue;
    int store_moves = (int)(rnd_next(&rng) & 1u);
    int moved = store_moves ? store : other;
    int onto = store_moves ? other : store;
    int32_t span = saved[moved].size + saved[onto].size - 1;
    int32_t offset = (rnd_next(&rng) & 1u)
        ? 0 : (int32_t)(rnd_next(&rng) % (uint64_t)span)
              - (saved[moved].size - 1);
    uint32_t target = saved[onto].addr + (uint32_t)offset;
    if (saved[moved].size > 1) target &= ~1u;
    int changed = (rnd_next(&rng) & 1u)
        ? alias_by_register(saved[moved].addr, target)
          || alias_by_index(&rng, moved, saved, saved_count, reads,
                            read_count, target)
        : alias_by_index(&rng, moved, saved, saved_count, reads, read_count,
                         target)
          || alias_by_register(saved[moved].addr, target);
    if (changed && valid_original_code(probe_original())
        && g_access_count == saved_count
        && accesses_overlap(&g_access[moved], &g_access[onto]))
      return 1;
    g_start_cpu = backup_cpu;
    memcpy(g_start_ram, backup_ram, sizeof backup_ram);
    g_start_hash = backup_hash;
    g_start_hash2 = backup_hash2;
  }
  probe_original();
  return 0;
}

static int directed_line_sets_word(uint64_t token, int reg)
{
  const struct directed_state *states;
  const struct directed_constraint *constraints;
  unsigned count;
  uint64_t tag = token & 0xFF00000000000000ull;
  if (tag == DIRECTED_TAG) {
    states = directed_states;
    constraints = directed_constraints;
    count = DIRECTED_STATE_COUNT;
  } else if (tag == INDEX_DIRECTED_TAG) {
    states = index_directed_states;
    constraints = index_directed_constraints;
    count = INDEX_DIRECTED_STATE_COUNT;
  } else {
    return 0;
  }
  uint32_t line = (uint32_t)((token >> 32) & 0xFFFFu);
  if (line >= count) return 0;
  for (unsigned index = 0; index < states[line].count; index++) {
    const struct directed_constraint *item =
        &constraints[states[line].first + index];
    if ((item->kind == DIR_D32 || item->kind == DIR_DW) && item->reg == (uint32_t)reg)
      return 1;
  }
  return 0;
}

static int is_caller_counter_line(uint64_t token)
{
  long line = (long)((token >> 32) & 0xFFFFFFu) - DIRECTED_WRITER_STATE_COUNT;
  return (token & 0xFF00000000000000ull) == DIRECTED_TAG && line >= 0
         && line < COUNTER_LINE_COUNT;
}

static int is_uncapped_line(uint64_t token)
{
  long line = (long)((token >> 32) & 0xFFFFFFu) - DIRECTED_WRITER_STATE_COUNT;
  return (token & 0xFF00000000000000ull) == DIRECTED_TAG
         && line < COUNTER_LINE_COUNT;
}

/* Whether the state just run was perturbed at fewer than all its sync points
   or at fewer than all the addresses it read. */
static int perturb_incomplete(void)
{
  return g_state_perturbed && (g_run[0].perturb_truncated || g_perturb_overflow);
}

static const char *perturb_incomplete_why(void)
{
  return g_run[0].perturb_truncated
             ? "its later sync points were past the perturbation budget"
             : "it read more addresses than the perturbation set holds";
}

/* The caller's values and the writer's lines run uncapped; a tool line keeps
   its other constraints but a counter it drew above the cap is rewritten,
   because thousands of 65,536-iteration lines cost minutes per run, and the
   rewrite is counted apart so it is never silent. A byte-wide line keeps its
   byte under the cap. */
static void cap_counters(uint64_t token)
{
  if (is_caller_counter_line(token)) return;
  for (int index = 0; index < CASE_COUNTER_COUNT; index++) {
    int reg = case_counters[index].reg;
    uint32_t *value = &g_start_cpu.d[reg];
    if ((*value & 0xFFFFu) <= COUNTER_CAP) continue;
    *value = (*value & 0xFFFF0000u) | ((*value & 0xFFFFu) % (COUNTER_CAP + 1u));
    g_state_capped |= 1 << index;
    if (directed_line_sets_word(token, reg))
      g_state_capped |= 1 << (index + CASE_COUNTER_TOOL_SHIFT);
  }
}

/* Puts each pinned byte where the neighbour's own run reads it; stops at
   the first read that is not the parent's (another instruction, ROM, a byte
   the run wrote first, or one another pin wants different), since the
   reads after it no longer correspond. */
static int apply_pins(const struct focus_pins *pins)
{
  int changed = 0;
  uint32_t generation = ++g_mark_generation;
  for (unsigned index = 0; index < pins->count; index++) {
    const struct pin_byte *pin = &pins->bytes[index];
    if (pin->event >= g_trace_read_count) break;
    const struct trace_event *read = &g_trace_reads[pin->event];
    if (read->slot != pin->slot || read->addr < 0xE00000u
        || !(read->from_start & (1u << pin->offset)))
      break;
    uint32_t offset = (read->addr + pin->offset) & 0xFFFFu;
    if (g_mark_serial[offset] == generation && g_pin_value[offset] != pin->value)
      break;
    g_mark_serial[offset] = generation;
    g_pin_value[offset] = pin->value;
    flag_address(offset, ADDR_DIRECTED);
    if (g_start_ram[offset] != pin->value) {
      start_put(offset, pin->value);
      changed = 1;
    }
  }
  return changed;
}

/* A focused state is a fresh draw from the generator, like a generated
   state, except for what its parent's branch conditions read on the way to
   the edge (focus_pins_for): those keep the parent's values, so the state
   takes the edge as often as the parent's decisions allow and is otherwise
   as independent of the parent as a random state.  Pointer repair runs as
   for a generated state. */
static int prepare_focus_state(uint64_t token)
{
  const struct focus_pins *pins = g_focus_pins;
  if (pins == NULL) die("a focused state without a parent");
  uint64_t rng = splitmix64(g_seed ^ splitmix64(token ^ 0xF0C05EEDu));
  randomise_cpu(&rng);
  for (uint32_t offset = 0; offset < 0x10000u; offset += 8u) {
    uint64_t value = rnd_next(&rng);
    for (unsigned index = 0; index < 8; index++)
      ram[offset + index] = (uint8_t)(value >> (8 * index));
  }
  ram_hash_reset();
  for (int bit = 0; bit < 64; bit++) {
    if (!(pins->regs & (1ull << bit))) continue;
    int reg = (bit >> 2) & 7;
    uint32_t mask = 0xFFu << (8 * (bit & 3));
    uint32_t *to = bit < 32 ? &g_cpu.d[reg] : &g_cpu.a[reg];
    uint32_t from = bit < 32 ? pins->cpu.d[reg] : pins->cpu.a[reg];
    *to = (*to & ~mask) | (from & mask);
  }
  if (pins->flags & 1u) g_cpu.x = pins->cpu.x;
  if (pins->flags & 2u) g_cpu.n = pins->cpu.n;
  if (pins->flags & 4u) g_cpu.z = pins->cpu.z;
  if (pins->flags & 8u) g_cpu.v = pins->cpu.v;
  if (pins->flags & 16u) g_cpu.c = pins->cpu.c;
  memcpy(&g_start_cpu, &g_cpu, sizeof g_start_cpu);
  memcpy(g_start_ram, ram, sizeof g_start_ram);
  g_start_hash = g_ram_hash;
  g_start_hash2 = g_ram_hash2;
  clear_address_flags();
  g_state_repairs = 0;
  g_state_mutation_rounds = 0;
  g_state_aliased = 0;
  g_state_divide_seeded = 0;
  g_state_capped = 0;
  cap_counters(token);
  uint32_t last_event = pins->count ? pins->bytes[pins->count - 1u].event : 0;
  uint64_t repair_rng = splitmix64(g_seed ^ splitmix64(token ^ 0xA1167EEDu));
  int code;
  for (int round = 0;; round++) {
    start_trace(TRACE_READS, last_event + 1u);
    code = probe_original();
    g_tracing = TRACE_OFF;
    if (code == JMP_FAULT && g_state_repairs < MAX_REPAIRS
        && repair_pointer(g_probe_fault_addr, &repair_rng)) {
      g_state_repairs++;
      continue;
    }
    if (round >= ALIGN_ROUNDS || !apply_pins(pins)) break;
  }
  if (!valid_original_code(code)) {
    g_invalid_reason = invalid_from_jump(code);
    return 0;
  }
  g_perturb_count = g_read_count;
  g_perturb_overflow = g_read_overflow;
  memcpy(g_perturb_set, g_reads, (size_t)g_read_count * sizeof g_reads[0]);
  return 1;
}

struct divisor_home {
  int reg;
  uint32_t addr;
  unsigned size;
  uint32_t old;
};

static int trapped_at(uint32_t site)
{
  return g_run[0].exit_kind == EXIT_DIVIDE && g_run[0].exit_site == site;
}

/* A random divisor is almost never zero, so one generated state in
   DIVIDE_SEED_SHARE that reaches a divide the tool cannot prove nonzero
   clears the start register or the RAM read whose value the divisor held
   and keeps the change when the original then traps at that divide. */
static void seed_zero_divisor(uint64_t *rng)
{
  int sites[CASE_DIVIDE_COUNT ? CASE_DIVIDE_COUNT : 1];
  int site_count = 0;
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++)
    if (g_divide_reached[index] && !case_divides[index].proven)
      sites[site_count++] = index;
  if (site_count == 0) return;
  int divide = sites[rnd_next(rng) % (unsigned)site_count];
  uint32_t site = case_divides[divide].site;
  uint16_t value = g_divide_value[divide];
  if (value == 0) return;
  struct divisor_home homes[DIVIDE_SEED_TRIES];
  int count = 0;
  for (int reg = 0; reg < 8 && count < DIVIDE_SEED_TRIES; reg++)
    if ((uint16_t)g_start_cpu.d[reg] == value)
      homes[count++] = (struct divisor_home){reg, 0, 0, g_start_cpu.d[reg]};
  for (int index = 0; index < g_read_count && count < DIVIDE_SEED_TRIES;
       index++) {
    const struct read_entry *read = &g_reads[index];
    uint32_t addr = read->addr;
    unsigned size = read->size;
    if (size == 4) {
      addr += 2u;
      size = 2;
    }
    if (start_get_sized(addr, size) != value) continue;
    homes[count++] = (struct divisor_home){-1, addr, size,
                                           start_get_sized(addr, size)};
  }
  for (int index = 0; index < count; index++) {
    const struct divisor_home *home = &homes[index];
    if (home->reg >= 0)
      g_start_cpu.d[home->reg] &= 0xFFFF0000u;
    else
      start_put_sized(home->addr, 0, home->size);
    if (probe_original() == JMP_EXIT && trapped_at(site)) {
      g_state_divide_seeded = 1;
      return;
    }
    if (home->reg >= 0)
      g_start_cpu.d[home->reg] = home->old;
    else
      start_put_sized(home->addr, home->old, home->size);
  }
  if (count > 0) probe_original();
}

static int prepare_state(uint64_t token, int kind)
{
  if (kind == KIND_FOCUSED) return prepare_focus_state(token);
  build_state(token);
  clear_address_flags();
  if (kind == KIND_DIRECTED) mark_directed_bytes(token);
  g_state_repairs = 0;
  g_state_mutation_rounds = 0;
  g_state_aliased = 0;
  g_state_divide_seeded = 0;
  g_state_capped = 0;
  int alias_tried = !(kind == KIND_GENERATED && alias_wanted(token));
  uint64_t rng = splitmix64(g_seed ^ splitmix64(token ^ 0xB0D4A11Eu));
  if (g_state_boundary) mutate_registers(&rng);
  if (kind == KIND_GENERATED
      || (token & 0xFF00000000000000ull) == INDEX_DIRECTED_TAG
      || (long)((token >> 32) & 0xFFFFFFu) >= DIRECTED_WRITER_STATE_COUNT)
    cap_counters(token);
  for (;;) {
    int code = probe_original();
    if (code == JMP_FAULT && kind != KIND_FOCUSED
        && g_state_repairs < MAX_REPAIRS
        && repair_pointer(g_probe_fault_addr, &rng)) {
      g_state_repairs++;
      continue;
    }
    if (!valid_original_code(code)) {
      g_invalid_reason = invalid_from_jump(code);
      return 0;
    }
    if (g_state_boundary && g_state_mutation_rounds < MUTATION_ROUNDS
        && mutate_reads(&rng)) {
      g_state_mutation_rounds++;
      continue;
    }
    if (!alias_tried) {
      alias_tried = 1;
      g_state_aliased = alias_state(token);
    }
    break;
  }
  if (kind == KIND_GENERATED && CASE_DIVIDE_COUNT > 0
      && (token >> 2) % DIVIDE_SEED_SHARE == 0)
    seed_zero_divisor(&rng);
  g_perturb_count = g_read_count;
  g_perturb_overflow = g_read_overflow;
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
  /* The game ends at a divide trap: no interrupt can wait on the time
     after the last sync. */
  if (g_run[0].exit_kind == EXIT_DIVIDE) return 1;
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

#if CASE_LIVE_ONLY
/* LIVE=1: registers and flags that no caller reads after the return
   (tools/liveness.py) are cleared on both sides before the comparison. */
static void clear_dead_outputs(struct cpu *cpu)
{
  for (int index = 0; index < 8; index++) {
    cpu->d[index] &= case_live_d[index];
    cpu->a[index] &= case_live_a[index];
  }
  if (!case_live_xnzvc[0]) cpu->x = 0;
  if (!case_live_xnzvc[1]) cpu->n = 0;
  if (!case_live_xnzvc[2]) cpu->z = 0;
  if (!case_live_xnzvc[3]) cpu->v = 0;
  if (!case_live_xnzvc[4]) cpu->c = 0;
}
#endif

static int compare_exit(struct failure *failure)
{
  if (g_run[0].exit_kind != g_run[1].exit_kind) {
    failure->kind = FAIL_EXIT_KIND;
    failure->index = SIZE_MAX;
    return 0;
  }
  if (g_run[0].exit_target != g_run[1].exit_target) {
    failure->kind = FAIL_EXIT_TARGET;
    failure->index = SIZE_MAX;
    return 0;
  }
  /* m68k_trap ends the game with the site's report, so registers, flags,
     time and RAM after it are never observed; the syncs before it are. */
  if (g_run[0].exit_kind == EXIT_DIVIDE) return 1;
  struct cpu original;
  struct cpu candidate;
  normalise_cpu(&original, &g_run[0].final_cpu);
  normalise_cpu(&candidate, &g_run[1].final_cpu);
  if (g_run[0].exit_kind != EXIT_RETURN) {
    original.pc = 0;
    original.jump_from = 0;
    original.jump_kind = 0;
    candidate.pc = 0;
    candidate.jump_from = 0;
    candidate.jump_kind = 0;
  } else {
#if CASE_LIVE_ONLY
    clear_dead_outputs(&original);
    clear_dead_outputs(&candidate);
#endif
  }
  failure->index = SIZE_MAX;
  return compare_cpus(&original, &candidate, compare_final_ram, failure);
}

static int g_directed_perturb = -1;

static void choose_state_flags(uint64_t token, int kind)
{
  if (kind == KIND_DIRECTED) {
    g_state_boundary = 0;
    g_state_perturbed = g_directed_perturb >= 0 ? g_directed_perturb
                                                : (int)(token & 1u);
  } else if (kind == KIND_FOCUSED) {
    g_state_boundary = focus_parent_is_writer(token)
                           ? 0 : (int)(focus_parent(token) & 1u);
    g_state_perturbed = (int)(token & 1u);
  } else {
    g_state_boundary = (int)(token & 1u);
    g_state_perturbed = (int)((token >> 1) & 1u);
  }
}

static int run_one(uint64_t token, int kind, struct failure *failure)
{
  g_current_token = token;
  g_original_timed_out = 0;
  choose_state_flags(token, kind);
  g_perturb_active = 0;
  int prepared = prepare_state(token, kind);
  if (g_original_timed_out) {
    failure->kind = FAIL_ORIGINAL_TIMEOUT;
    return -1;
  }
  if (!prepared) return 0;
  g_perturb_active = g_state_perturbed;
  g_perturb_token = token;

  g_run_serial++;
  int code = run_original_side();
  if (g_original_timed_out) {
    g_perturb_active = 0;
    failure->kind = FAIL_ORIGINAL_TIMEOUT;
    return -1;
  }
  if (!valid_original_code(code)) {
    g_invalid_reason = g_perturb_active ? INVALID_PERTURBED_FAULT
                                        : invalid_from_jump(code);
    g_perturb_active = 0;
    return 0;
  }
  memcpy(&g_run[0].final_cpu, &g_cpu, sizeof g_cpu);
  memcpy(g_run[0].final_ram, ram, sizeof g_run[0].final_ram);

#if CASE_COVERAGE_ONLY
  g_perturb_active = 0;
  return 1;
#endif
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
  } else if (code == JMP_EXIT) {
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
  if (!compare_exit(failure)) return -1;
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
         "mutation_rounds=%d aliased=%d\n", g_state_boundary,
         g_state_perturbed, g_state_repairs, g_state_mutation_rounds,
         g_state_aliased);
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
  case FAIL_ORIGINAL_TIMEOUT: return "original_timeout";
  case FAIL_LEFT_FUNCTION: return "left_function";
  case FAIL_EXTRA_READ: return "extra_read";
  case FAIL_EXIT_KIND: return "exit_kind";
  case FAIL_EXIT_TARGET: return "exit_target";
  default: return "unknown";
  }
}

static const char *exit_kind_name(int kind)
{
  switch (kind) {
  case EXIT_RETURN: return "return";
  case EXIT_JUMP: return "jump";
  case EXIT_FALL: return "fall";
  case EXIT_COMPUTED: return "computed";
  case EXIT_DIVIDE: return "divide_by_zero";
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
         : kind == KIND_FOCUSED ? "focused (a neighbour of a generated or writer state)"
         : "generated");
  if (kind == KIND_FOCUSED)
    printf("  parent %s state token=%" PRIu64 "\n",
           focus_parent_is_writer(g_current_token) ? "writer directed"
                                                   : "generated",
           focus_parent(g_current_token));
  print_registers_before();
  const char *where = failure->index == SIZE_MAX
                      ? (g_run[0].exit_kind == EXIT_RETURN ? "the return"
                                                            : "the exit")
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
    printf("  candidate exceeded the instruction, sync or perturbation "
           "budget (the original stayed within them)\n");
    break;
  case FAIL_CANDIDATE_TIMEOUT:
    printf("  candidate did not terminate within %d seconds\n",
           STATE_ALARM_SECONDS);
    break;
  case FAIL_ORIGINAL_TIMEOUT:
    printf("  the original was still running after %d s of wall time, "
           "inside its instruction and sync budgets (it had run %" PRId64
           " instructions and %zu sync points); what is compared may not "
           "depend on machine load, so the run stops instead of discarding "
           "the state\n", STATE_ALARM_SECONDS, g_run[0].insns,
           g_run[0].count);
    break;
  case FAIL_LEFT_FUNCTION:
    printf("  candidate left the function\n");
    break;
  case FAIL_EXTRA_READ:
    printf("  candidate read RAM at %08" PRIX32 ", a byte the original did "
           "not read in this state; read only what the original reads\n",
           failure->ram_address);
    break;
  case FAIL_EXIT_KIND:
  case FAIL_EXIT_TARGET:
    printf("  exit differs: original kind=%s target=%06" PRIX32
           " candidate kind=%s target=%06" PRIX32 "\n",
           exit_kind_name(g_run[0].exit_kind), g_run[0].exit_target,
           exit_kind_name(g_run[1].exit_kind), g_run[1].exit_target);
    break;
  default:
    printf("  comparison failed\n");
    break;
  }
}

/* A writer token's line field is replica * lines + line. */
static uint64_t writer_line(uint64_t token)
{
  return ((token >> 32) & 0xFFFFFFu)
         % (DIRECTED_WRITER_LINE_COUNT ? DIRECTED_WRITER_LINE_COUNT : 1);
}

/* The replicas of one writer line are one sample the writer chose, so an
   edge takes one parent per line and counts one root per line. */
static int writer_line_is_parent(int edge, uint64_t token)
{
  for (unsigned index = 0; index < g_edge_writer_parent_count[edge]; index++)
    if (writer_line(g_edge_writer_parent[edge][index]) == writer_line(token))
      return 1;
  return 0;
}

static void note_edge_root(int edge, int run_kind, uint64_t token)
{
  int writer = run_kind == KIND_FOCUSED && focus_parent_is_writer(token);
  uint64_t root = run_kind != KIND_FOCUSED ? token
                  : writer ? writer_line(focus_parent(token))
                           : focus_parent(token);
  unsigned *count = &g_edge_root_count[edge][writer];
  for (unsigned index = 0; index < *count; index++)
    if (g_edge_root[edge][writer][index] == root) return;
  if (*count < MIN_EDGE_ROOTS) g_edge_root[edge][writer][(*count)++] = root;
}

/* A writer chooses its lines, so they may share whatever makes a wrong copy
   look right; at most half the independent samples an edge needs may be
   writer lines, the rest are generated states. */
static unsigned edge_roots(int edge)
{
  unsigned writer = g_edge_root_count[edge][1];
  if (writer > g_min_edge_roots / 2) writer = g_min_edge_roots / 2;
  return g_edge_root_count[edge][0] + writer;
}

static int writer_root_wanted(int edge)
{
  unsigned writer = g_edge_root_count[edge][1];
  return edge_roots(edge) < g_min_edge_roots
         && writer < g_min_edge_roots / 2
         && writer < g_edge_writer_parent_count[edge];
}

static void commit_coverage(int run_kind, uint64_t token)
{
  /* Focused states count as generated ones, so every proof check below and
     in coverage_failure sees them too. */
  int kind = run_kind == KIND_DIRECTED ? KIND_DIRECTED : KIND_GENERATED;
  if (g_state_perturbed && !is_uncapped_line(token)) {
    g_perturbed_compared++;
    if (perturb_incomplete() && ++g_perturbed_truncated <= NO_RETURN_SHOWN)
      printf("perturbed state %" PRIu64 ": %s; compared, counted as cut "
             "short\n", token, perturb_incomplete_why());
  }
  for (int index = 0; index < CASE_COUNTER_COUNT; index++) {
    if (g_state_capped & (1 << index)) g_counter_capped[index]++;
    if (g_state_capped & (1 << (index + CASE_COUNTER_TOOL_SHIFT)))
      g_counter_tool_capped[index]++;
  }
  if (g_run[0].exit_kind == EXIT_DIVIDE) {
    int divide = divide_index(g_run[0].exit_site);
    if (divide >= 0 && case_divides[divide].proven) {
      g_divide_proven_hits[divide]++;
      g_proof_contradicted = 1;
    }
  }
  for (int slot = 0; slot < CASE_INSN_COUNT; slot++)
    if (g_run[0].insn_seen[slot]) g_insn_states[kind][slot]++;
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
    if (!g_run[0].edge_seen[edge]) continue;
    g_edge_states[kind][edge]++;
    if (run_kind == KIND_FOCUSED) g_edge_focused[edge]++;
    if (run_kind != KIND_DIRECTED) note_edge_root(edge, run_kind, token);
    if (run_kind == KIND_GENERATED
        && g_edge_parent_count[edge] < PARENTS_PER_EDGE)
      g_edge_parent[edge][g_edge_parent_count[edge]++] = token;
    if (run_kind == KIND_DIRECTED && is_writer_token(token)
        && g_edge_writer_parent_count[edge] < PARENTS_PER_EDGE
        && !writer_line_is_parent(edge, token))
      g_edge_writer_parent[edge][g_edge_writer_parent_count[edge]++] = token;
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

static void note_exit_state(int run_kind)
{
  if (run_kind == KIND_DIRECTED) return;
  int kind = g_run[0].exit_kind;
  if (kind == EXIT_DIVIDE) {
    int divide = divide_index(g_run[0].exit_site);
    if (divide >= 0) g_divide_zero_states[divide]++;
    if (g_state_divide_seeded) g_divide_seeded_states++;
    return;
  }
  if (kind < EXIT_RETURN || kind > EXIT_COMPUTED) return;
  g_exit_kinds_seen |= 1u << kind;
  if (kind != EXIT_RETURN) g_exit_states++;
  if (kind == EXIT_COMPUTED) {
    int matched = 0;
    for (int index = 0; index < CASE_JUMP_TARGET_COUNT; index++) {
      if (case_jump_targets[index].site == g_run[0].exit_site
          && case_jump_targets[index].target == g_run[0].exit_target) {
        g_jump_target_seen[index]++;
        matched = 1;
      }
    }
    if (!matched) g_outside_target_states++;
  }
}

static void note_index_exit_state(void)
{
  if (g_run[0].exit_kind != EXIT_COMPUTED) return;
  for (int index = 0; index < CASE_JUMP_TARGET_COUNT; index++) {
    if (case_jump_targets[index].site == g_run[0].exit_site
        && case_jump_targets[index].target == g_run[0].exit_target)
      g_jump_target_seen[index]++;
  }
}

static unsigned jump_targets_seen(void)
{
  unsigned seen = 0;
  for (int index = 0; index < CASE_JUMP_TARGET_COUNT; index++)
    if (g_jump_target_seen[index]) seen++;
  return seen;
}

static unsigned exit_kinds_total(void)
{
  unsigned bits = 0;
  for (int index = 0; index < CASE_EXIT_COUNT; index++) {
    if (case_exits[index].kind <= EXIT_COMPUTED)
      bits |= 1u << case_exits[index].kind;
  }
  return bits;
}

static unsigned zero_divisor_sites(void)
{
  unsigned seen = 0;
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++)
    if (!case_divides[index].proven && g_divide_zero_states[index]) seen++;
  return seen;
}

static unsigned unproven_divides(void)
{
  unsigned count = 0;
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++)
    if (!case_divides[index].proven) count++;
  return count;
}

static unsigned unreachable_count(void)
{
  unsigned count = 0;
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++)
    if (case_edge_dead[edge]) count++;
  return count;
}

static unsigned count_bits(unsigned value)
{
  unsigned count = 0;
  while (value) {
    count += value & 1u;
    value >>= 1;
  }
  return count;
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
    if (case_insn_dead[slot]) {
      unsigned long long reached = g_insn_states[KIND_GENERATED][slot]
                                   + g_insn_states[KIND_DIRECTED][slot];
      printf("instruction %06" PRIX32 " unreachable (proven), states "
             "reaching it=%llu\n", case_insns[slot], reached);
      if (reached) g_proof_contradicted = 1;
      seen++;
      continue;
    }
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
           "directed=%llu roots=%u+%u\n", case_edges[edge].from,
           case_edges[edge].to, generated, g_edge_focused[edge],
           g_edge_states[KIND_DIRECTED][edge], g_edge_root_count[edge][0],
           g_edge_root_count[edge][1]);
    if (case_edge_dead[edge]) {
      printf("edge %06" PRIX32 " -> %06" PRIX32 " infeasible (proven), not "
             "required\n", case_edges[edge].from, case_edges[edge].to);
      if (generated || g_edge_states[KIND_DIRECTED][edge])
        g_proof_contradicted = 1;
      edges++;
      continue;
    }
    if (generated < rarest) rarest = generated;
    if (generated >= min_edge_states && edge_roots(edge) >= g_min_edge_roots) {
      edges++;
      continue;
    }
    printf("uncovered edge %06" PRIX32 " -> %06" PRIX32 ": %llu generated "
           "states from %u independent roots (%u generated, %u writer lines, "
           "at most %u of them counted), minimum %llu states from %u roots\n",
           case_edges[edge].from, case_edges[edge].to, generated,
           edge_roots(edge), g_edge_root_count[edge][0],
           g_edge_root_count[edge][1], g_min_edge_roots / 2, min_edge_states,
           g_min_edge_roots);
    failures = 1;
  }
  for (int target = 0; target < CASE_JUMP_TARGET_COUNT; target++) {
    if (g_jump_target_seen[target]) continue;
    printf("uncovered jump target %06" PRIX32 " -> %06" PRIX32 "\n",
           case_jump_targets[target].site, case_jump_targets[target].target);
    failures = 1;
  }
  for (int loop = 0; loop < CASE_LOOP_COUNT; loop++) {
    printf("loop %06" PRIX32 " back %06" PRIX32 " generated entered=%llu "
           "zero=%llu one=%llu many=%llu directed entered=%llu%s%s%s\n",
           case_loops[loop].head, case_loops[loop].back,
           g_loop_entered[KIND_GENERATED][loop], g_loop_zero[KIND_GENERATED][loop],
           g_loop_one[KIND_GENERATED][loop], g_loop_many[KIND_GENERATED][loop],
           g_loop_entered[KIND_DIRECTED][loop],
           case_loop_proven_zero[loop] ? " zero=impossible(proven)" : "",
           case_loop_proven_one[loop] ? " one=impossible(proven)" : "",
           case_loop_proven_many[loop] ? " many=impossible(proven)" : "");
    if ((case_loop_proven_zero[loop]
         && (g_loop_zero[KIND_GENERATED][loop]
             || g_loop_zero[KIND_DIRECTED][loop]))
        || (case_loop_proven_one[loop]
            && (g_loop_one[KIND_GENERATED][loop]
                || g_loop_one[KIND_DIRECTED][loop]))
        || (case_loop_proven_many[loop]
            && (g_loop_many[KIND_GENERATED][loop]
                || g_loop_many[KIND_DIRECTED][loop]))) {
      printf("loop %06" PRIX32 ": a state reached a count the tool proved "
             "impossible\n", case_loops[loop].head);
      g_proof_contradicted = 1;
    }
    if (case_insn_dead[g_loop_head_slot[loop]]
        || (g_loop_back_edge[loop] >= 0
            && case_edge_dead[g_loop_back_edge[loop]])) {
      printf("loop %06" PRIX32 " unreachable or never repeated (proven), "
             "not required\n", case_loops[loop].head);
      continue;
    }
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
    if (!case_loop_proven_many[loop] && g_loop_many[KIND_GENERATED][loop] == 0) {
      printf("uncovered loop %06" PRIX32 ": no many-iteration state\n",
             case_loops[loop].head);
      failures = 1;
    }
  }
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++) {
    printf("divide %06" PRIX32 " zero_divisor_states=%llu%s\n",
           case_divides[index].site, g_divide_zero_states[index],
           case_divides[index].proven ? " (divisor proven nonzero)" : "");
    if (g_divide_proven_hits[index])
      printf("divide %06" PRIX32 ": %llu state(s) divided by zero where the "
             "tool proved the divisor nonzero\n", case_divides[index].site,
             g_divide_proven_hits[index]);
    if (!case_divides[index].proven && g_divide_zero_states[index] == 0) {
      printf("uncovered divide %06" PRIX32 ": no generated state divides by "
             "zero there, and the tool cannot prove the divisor nonzero\n",
             case_divides[index].site);
      failures = 1;
    }
  }
  if (g_proof_contradicted) {
    printf("a state (generated, focused or directed) reached an edge, "
           "instruction, loop count or zero divisor the tool proved "
           "impossible: the proof is wrong\n");
    failures = 2;
  }
  printf("coverage insns=%u/%d edges=%u/%d min_edge_states=%llu "
         "min_edge_roots=%u rarest_edge_states=%llu (generated states "
         "only)\n", seen, CASE_INSN_COUNT, edges, CASE_EDGE_COUNT,
         min_edge_states, g_min_edge_roots, CASE_EDGE_COUNT ? rarest : 0ull);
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
  g_loop_back_edge = malloc((CASE_LOOP_COUNT ? CASE_LOOP_COUNT : 1)
                            * sizeof *g_loop_back_edge);
  g_divide_slot = malloc((CASE_INSN_COUNT ? CASE_INSN_COUNT : 1)
                         * sizeof *g_divide_slot);
  if (g_sync_slot == NULL || g_edge_head == NULL || g_edge_next == NULL
      || g_edge_loop == NULL || g_loop_head_slot == NULL
      || g_loop_back_edge == NULL || g_divide_slot == NULL)
    die("out of memory for the static tables");
  for (int slot = 0; slot < CASE_INSN_COUNT; slot++) {
    g_edge_head[slot] = -1;
    g_divide_slot[slot] = -1;
  }
  for (int index = 0; index < CASE_DIVIDE_COUNT; index++) {
    int slot = find_slot(case_divides[index].site);
    if (slot < 0) die("a divide site is not an instruction");
    g_divide_slot[slot] = index;
  }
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
    g_loop_back_edge[loop] = -1;
    for (int edge = 0; edge < CASE_EDGE_COUNT; edge++) {
      if (case_edges[edge].from == case_loops[loop].back
          && case_edges[edge].to == case_loops[loop].head) {
        g_edge_loop[edge] = loop;
        g_loop_back_edge[loop] = edge;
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
  "perturbed_faults", "no_return",
};

static unsigned long long g_invalid_counts[INVALID_REASONS];

static unsigned long long g_no_return_shown;

/* The original that does not return within INSN_BUDGET instructions, or
   provably never returns, gives no outcome to compare: the state is
   discarded and the candidate is not run on it. */
static void count_invalid(uint64_t token)
{
  g_invalid_counts[g_invalid_reason]++;
  if (g_invalid_reason != INVALID_NO_RETURN
      && g_invalid_reason != INVALID_BUDGET)
    return;
  if (++g_no_return_shown > NO_RETURN_SHOWN) return;
  if (g_invalid_reason == INVALID_NO_RETURN)
    printf("original does not return (state %" PRIu64 "): loop head %06"
           PRIX32 " came back with the same registers, flags and RAM after "
           "%" PRIu64 " back edges; discarded, not compared\n", token,
           g_no_return_pc, g_no_return_steps);
  else if (g_invalid_reason == INVALID_BUDGET && g_run[0].budget_kind == 2)
    printf("original does not return (state %" PRIu64 ") within %u sync "
           "points; discarded, not compared\n", token, SYNC_CAP);
  else
    printf("original does not return (state %" PRIu64 ") within %d "
           "instructions; discarded, not compared\n", token, g_insn_budget);
}

static unsigned long long original_no_return(void)
{
  return g_invalid_counts[INVALID_NO_RETURN] + g_invalid_counts[INVALID_BUDGET];
}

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

static int counter_index(unsigned reg)
{
  for (int index = 0; index < CASE_COUNTER_COUNT; index++)
    if (case_counters[index].reg == reg) return index;
  return -1;
}

/* Bit mask of the counter's dbf loops that took more than COUNTER_CAP back
   edges, each on its own, in the original run just made. */
static uint64_t counter_loops_above_cap(int index)
{
  uint64_t above = 0;
  for (int loop = 0; loop < CASE_LOOP_COUNT && loop < 64; loop++)
    if (((case_counters[index].loops >> loop) & 1u)
        && g_run[0].loop_count[loop] > COUNTER_CAP)
      above |= 1ull << loop;
  return above;
}

/* Bit mask of every counter's dbf loops whose head the original run just
   made reached. */
static uint64_t counter_loops_entered(void)
{
  uint64_t entered = 0;
  for (int index = 0; index < CASE_COUNTER_COUNT; index++)
    for (int loop = 0; loop < CASE_LOOP_COUNT && loop < 64; loop++)
      if (((case_counters[index].loops >> loop) & 1u)
          && g_run[0].insn_seen[g_loop_head_slot[loop]])
        entered |= 1ull << loop;
  return entered;
}

static void print_loop_heads(uint64_t mask)
{
  const char *separator = "";
  for (int loop = 0; loop < CASE_LOOP_COUNT && loop < 64; loop++) {
    if (!((mask >> loop) & 1u)) continue;
    printf("%s%06" PRIX32, separator, case_loops[loop].head);
    separator = ",";
  }
}

enum {
  COUNTER_LINE_COVERED,
  COUNTER_LINE_FAILED,
  COUNTER_LINE_BUDGET
};

/* A caller-value line runs uncapped and needs a compared state both
   unperturbed and perturbed at every sync point and every address it read:
   each fill that is valid unperturbed is run again perturbed, so the
   perturbed variant tests the same input. A dbf loop of the counter counts
   as run above the cap only on a fill where it took more than COUNTER_CAP
   back edges in total, in one run, in both passes; a line above the cap
   keeps trying fills while a loop of its counter has not yet run above the
   cap on that line, so each caller value is compared on every loop it
   reaches, not only the first value that reached it. Returns -1 on a
   comparison failure, else a COUNTER_LINE_ outcome (FAILED after printing
   a RESULT FAIL). */
static int run_counter_line(long line, long counter_line,
                            unsigned long long valid[KINDS],
                            unsigned long long *invalid,
                            struct failure *failure, uint64_t *above_cap)
{
  const struct directed_constraint *item =
      &directed_constraints[directed_states[line].first];
  int index = counter_index((unsigned)item->reg);
  uint64_t wanted = index >= 0 && (item->value & 0xFFFFu) > COUNTER_CAP
                        ? case_counters[index].loops : 0;
  uint64_t line_above = 0;
  long plain = 0, perturbed = 0, attempts = 0, perturbed_attempt = 0;
  int cut_short = 0;
  int last_reason = INVALID_NONE;
  uint32_t last_fault_pc = 0;
  for (; attempts < COUNTER_LINE_ATTEMPTS && !cut_short
         && (!perturbed || (wanted & ~line_above));
       attempts++) {
    uint64_t token = DIRECTED_TAG | ((uint64_t)(unsigned)line << 32)
                     | (uint64_t)(unsigned)attempts;
    uint64_t plain_above = 0;
    for (int pass = 0; pass < 2; pass++) {
      g_directed_perturb = pass;
      memset(failure, 0, sizeof *failure);
      int outcome = run_one(token, KIND_DIRECTED, failure);
      g_directed_perturb = -1;
      if (outcome < 0) return -1;
      if (outcome == 0) {
        (*invalid)++;
        count_invalid(token);
        last_reason = g_invalid_reason;
        last_fault_pc = g_cpu.insn_pc & 0xFFFFFFu;
        break;
      }
      valid[KIND_DIRECTED]++;
      commit_coverage(KIND_DIRECTED, token);
      uint64_t above = index >= 0 ? counter_loops_above_cap(index) : 0;
      if (pass == 0) {
        plain++;
        plain_above = above;
      } else if (perturb_incomplete()) {
        cut_short = 1;
      } else {
        if (!perturbed) perturbed_attempt = attempts + 1;
        perturbed++;
        line_above |= plain_above & above;
        if (index >= 0) above_cap[index] |= plain_above & above;
      }
    }
  }
  if (perturbed) {
    printf("counter line %ld (d%u.w=0x%04X): compared unperturbed and "
           "perturbed at every sync point on the same fill (attempt %ld); "
           "loops of d%u above 0x%X in both passes so far: ", counter_line,
           (unsigned)item->reg, (unsigned)item->value, perturbed_attempt,
           (unsigned)item->reg, COUNTER_CAP);
    if (index >= 0 && above_cap[index]) print_loop_heads(above_cap[index]);
    else printf("none");
    printf("\n");
    return COUNTER_LINE_COVERED;
  }
  if (cut_short) {
    printf("counter line %ld (d%u.w=0x%04X): the perturbed variant was cut "
           "short (%s), so its later reads were never checked against stale "
           "values\n", counter_line, (unsigned)item->reg,
           (unsigned)item->value, perturb_incomplete_why());
    return COUNTER_LINE_BUDGET;
  }
  printf("counter line %ld (d%u.w=0x%04X, a value a caller loads): %s in %ld "
         "attempts (last: %s at pc=%06" PRIX32 ")\n", counter_line,
         (unsigned)item->reg, (unsigned)item->value,
         plain ? "no fill valid unperturbed was also valid perturbed"
               : "no valid state", attempts, invalid_names[last_reason],
         last_fault_pc);
  printf("RESULT FAIL status=FAIL reason=%s\n",
         plain ? "counter_line_unperturbed" : "caller_counter_uncovered");
  return COUNTER_LINE_FAILED;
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
  if (min_edge_states < MIN_EDGE_ROOTS)
    g_min_edge_roots = (unsigned)min_edge_states;

  /* sigaction, not signal: under _POSIX_C_SOURCE glibc's signal() resets
     the handler after one delivery, and the next alarm kills the process. */
  struct sigaction alarm_action;
  memset(&alarm_action, 0, sizeof alarm_action);
  alarm_action.sa_handler = alarm_handler;
  sigemptyset(&alarm_action.sa_mask);
  if (sigaction(SIGALRM, &alarm_action, NULL) != 0)
    die("cannot install the SIGALRM handler");
  check_cpu_layout();
  build_tables();
  allocate_runs();
  allocate_trace();
  init_salt();

  unsigned long long valid[KINDS] = { 0, 0 };
  unsigned long long invalid = 0;
  unsigned long long boundary_states = 0;
  unsigned long long perturbed_states = 0;
  unsigned long long repaired_states = 0;
  unsigned long long aliased_states = 0;
  struct failure failure;

  long infeasible_lines = 0;
  unsigned long long writer_perturbed[DIRECTED_WRITER_LINE_COUNT
                                      ? DIRECTED_WRITER_LINE_COUNT : 1];
  unsigned long long writer_cut_short[DIRECTED_WRITER_LINE_COUNT
                                      ? DIRECTED_WRITER_LINE_COUNT : 1];
  uint64_t writer_entered[DIRECTED_WRITER_LINE_COUNT
                          ? DIRECTED_WRITER_LINE_COUNT : 1];
  uint64_t writer_entered_full[DIRECTED_WRITER_LINE_COUNT
                               ? DIRECTED_WRITER_LINE_COUNT : 1];
  memset(writer_perturbed, 0, sizeof writer_perturbed);
  memset(writer_cut_short, 0, sizeof writer_cut_short);
  memset(writer_entered, 0, sizeof writer_entered);
  memset(writer_entered_full, 0, sizeof writer_entered_full);
  long counter_lines_cut_short = 0;
  uint64_t counter_above_cap[CASE_COUNTER_COUNT ? CASE_COUNTER_COUNT : 1];
  memset(counter_above_cap, 0, sizeof counter_above_cap);
  for (long line = 0; line < DIRECTED_STATE_COUNT; line++) {
    long got = 0;
    long attempts = 0;
    long counter_line = line - DIRECTED_WRITER_STATE_COUNT;
    int is_writer_line = counter_line < 0;
    int is_counter_line = counter_line >= 0 && counter_line < COUNTER_LINE_COUNT;
    int tool_line = counter_line >= COUNTER_LINE_COUNT;
    long attempt_cap = tool_line ? TOOL_DIRECTED_ATTEMPTS
                                 : directed_variants * DIRECTED_ATTEMPT_FACTOR;
    int last_reason = INVALID_NONE;
    uint32_t last_fault_pc = 0, last_fault_addr = 0;
    if (is_counter_line) {
      int outcome = run_counter_line(line, counter_line, valid, &invalid,
                                     &failure, counter_above_cap);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_DIRECTED, line);
      if (outcome == COUNTER_LINE_FAILED) return 1;
      if (outcome == COUNTER_LINE_BUDGET) counter_lines_cut_short++;
      continue;
    }
    while (got < directed_variants && attempts < attempt_cap) {
      /* A writer's replicas (replica * lines + line) alternate which
         variant they try first, so each line, above the cap or not, is also
         checked against stale reads. */
      uint64_t low = (uint64_t)(unsigned)attempts;
      if (is_writer_line)
        low ^= (uint64_t)((line / (DIRECTED_WRITER_LINE_COUNT
                                   ? DIRECTED_WRITER_LINE_COUNT : 1)) & 1);
      uint64_t token = DIRECTED_TAG | ((uint64_t)(unsigned)line << 32) | low;
      attempts++;
      memset(&failure, 0, sizeof failure);
      int outcome = run_one(token, KIND_DIRECTED, &failure);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_DIRECTED, line);
      if (outcome == 0) {
        invalid++;
        count_invalid(token);
        last_reason = g_invalid_reason;
        last_fault_pc = g_cpu.insn_pc & 0xFFFFFFu;
        last_fault_addr = g_run[0].fault_addr;
        continue;
      }
      valid[KIND_DIRECTED]++;
      got++;
      if (is_writer_line) {
        long writer = line % (DIRECTED_WRITER_LINE_COUNT
                              ? DIRECTED_WRITER_LINE_COUNT : 1);
        uint64_t entered = counter_loops_entered();
        writer_entered[writer] |= entered;
        if (g_state_perturbed && perturb_incomplete())
          writer_cut_short[writer]++;
        else if (g_state_perturbed) {
          writer_perturbed[writer]++;
          writer_entered_full[writer] |= entered;
        }
      }
      commit_coverage(KIND_DIRECTED, token);
    }
    if (got == 0 && directed_variants > 0) {
      /* A pair or relation the tool drew can fix input values the original
         cannot run on (an odd word index, a pointer of 1, an index past a
         ROM table): no state with those values exists, in the game either.
         A writer's states.txt line states a real input and must run. */
      if (tool_line) {
        if (++infeasible_lines <= INFEASIBLE_LINES_SHOWN)
          printf("directed tool line %ld infeasible: the original is "
                 "invalid in all %ld attempts (last: %s at pc=%06" PRIX32
                 " address=%08" PRIX32 "), not compared\n",
                 counter_line - COUNTER_LINE_COUNT, attempts,
                 invalid_names[last_reason], last_fault_pc,
                 last_fault_addr);
        continue;
      }
      printf("directed state line %ld never produced a valid state\n", line);
      printf("RESULT FAIL status=FAIL reason=directed_state_invalid\n");
      return 1;
    }
  }
  printf("directed tool lines=%ld infeasible=%ld caller_counter_lines=%d\n",
         (long)DIRECTED_STATE_COUNT - DIRECTED_WRITER_STATE_COUNT
             - COUNTER_LINE_COUNT,
         infeasible_lines, COUNTER_LINE_COUNT);
  for (int writer = 0; writer < DIRECTED_WRITER_LINE_COUNT; writer++) {
    printf("writer line %d: perturbed replicas compared in full=%llu, cut "
           "short=%llu\n", writer + 1, writer_perturbed[writer],
           writer_cut_short[writer]);
    /* A complete replica that skipped a counted loop the line reaches says
       nothing about stale reads in that loop. */
    uint64_t missing = writer_entered[writer] & ~writer_entered_full[writer];
    if ((writer_perturbed[writer] && !missing) || directed_variants == 0)
      continue;
    if (missing) {
      printf("writer line %d: no replica perturbed in full ran through the "
             "counted loop(s) ", writer + 1);
      print_loop_heads(missing);
      printf(" that its other replicas reach\n");
    } else {
      printf("writer line %d: no perturbed variant was compared in full\n",
             writer + 1);
    }
    printf("RESULT FAIL status=FAIL reason=%s\n",
           writer_cut_short[writer] ? "writer_line_perturb_budget"
                                    : "writer_line_unperturbed");
    return 1;
  }
  if (counter_lines_cut_short) {
    printf("%ld caller value line(s) could not be perturbed at every sync "
           "point and address; the function is refused rather than tested "
           "without it\n", counter_lines_cut_short);
    printf("RESULT FAIL status=FAIL reason=counter_line_perturb_budget\n");
    return 1;
  }
  for (int index = 0; index < CASE_COUNTER_COUNT; index++) {
    uint64_t missing = case_counters[index].loops & ~counter_above_cap[index];
    if (!case_counters[index].above_cap || !missing) continue;
    printf("counter d%u: a caller loads it above 0x%X, but no caller value "
           "line ran the dbf loop(s) ", (unsigned)case_counters[index].reg,
           COUNTER_CAP);
    print_loop_heads(missing);
    printf(" above 0x%X in total in one run, unperturbed and perturbed in "
           "full\n",
           COUNTER_CAP);
    printf("RESULT FAIL status=FAIL reason=caller_counter_loop_uncovered\n");
    return 1;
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
      count_invalid(token);
      continue;
    }
    valid[KIND_GENERATED]++;
    random_valid++;
    if (g_state_boundary) boundary_states++;
    if (g_state_perturbed) perturbed_states++;
    if (g_state_repairs) repaired_states++;
    if (g_state_aliased) aliased_states++;
    commit_coverage(KIND_GENERATED, token);
    note_exit_state(KIND_GENERATED);
  }

  unsigned long long focused_valid = 0;
  unsigned long long focused_from_writer = 0;
  long focus_attempts = 0;
  long focus_budget = states / 2 + 1000;
  for (int edge = 0; edge < CASE_EDGE_COUNT && random_valid >= states; edge++) {
    long tries = 0;
    long cap = (long)min_edge_states * FOCUS_ATTEMPT_FACTOR;
    /* A writer's states.txt line that reaches the edge is a parent too: its
       neighbours are tool-generated and count, the line itself never does. */
    unsigned generated_parents = g_edge_parent_count[edge];
    unsigned writer_parents = g_edge_writer_parent_count[edge];
    unsigned parents = generated_parents + writer_parents;
    /* An edge short of independent roots fails coverage whatever happens
       here, but its whole focus budget is still spent: a wrong copy on the
       edge then fails on a counterexample, not only on coverage. */
    while ((g_edge_states[KIND_GENERATED][edge] < min_edge_states
            || edge_roots(edge) < g_min_edge_roots)
           && parents > 0 && tries < cap
           && focus_attempts < focus_budget) {
      unsigned pick = g_edge_states[KIND_GENERATED][edge] >= min_edge_states
                              && writer_root_wanted(edge)
                      ? generated_parents + (unsigned)(tries % writer_parents)
                      : (unsigned)(tries % parents);
      uint64_t token = pick < generated_parents
          ? FOCUS_TAG | (g_edge_parent[edge][pick] << 24)
          : FOCUS_WRITER_TAG
                | ((uint64_t)(edge * PARENTS_PER_EDGE
                              + (pick - generated_parents)) << 24);
      token |= (uint64_t)focus_attempts & 0xFFFFFFu;
      tries++;
      g_focus_pins = focus_pins_for(edge, pick, generated_parents);
      if (g_focus_pins == NULL) continue;
      focus_attempts++;
      memset(&failure, 0, sizeof failure);
      int outcome = run_one(token, KIND_FOCUSED, &failure);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_FOCUSED, -1);
      if (outcome == 0) {
        invalid++;
        count_invalid(token);
        continue;
      }
      focused_valid++;
      if (focus_parent_is_writer(token)) focused_from_writer++;
      commit_coverage(KIND_FOCUSED, token);
      note_exit_state(KIND_FOCUSED);
    }
  }

  unsigned long long writer_slots = 0;
  for (int edge = 0; edge < CASE_EDGE_COUNT; edge++)
    writer_slots += g_edge_writer_parent_count[edge];
  printf("focused states from writer parents=%llu of %llu (writer parent "
         "slots over the edges: %llu)\n", focused_from_writer, focused_valid,
         writer_slots);
  printf("focus parents usable=%llu without an unperturbed traced path to "
         "the edge=%llu; pinned per usable parent: register bytes=%.1f of 64, "
         "read bytes=%.1f\n", g_focus_parents_usable, g_focus_parents_unusable,
         g_focus_parents_usable
             ? (double)g_focus_pinned_reg_bytes / g_focus_parents_usable : 0.0,
         g_focus_parents_usable
             ? (double)g_focus_pinned_ram_bytes / g_focus_parents_usable : 0.0);
  printf("states generated_valid=%llu directed_valid=%llu invalid=%llu "
         "attempts=%ld (", valid[KIND_GENERATED], valid[KIND_DIRECTED],
         invalid, attempts);
  for (int reason = 1; reason < INVALID_REASONS; reason++)
    printf("%s%s=%llu", reason == 1 ? "" : " ", invalid_names[reason],
           g_invalid_counts[reason]);
  printf(")\n");
  printf("generated: boundary=%llu perturbed_at_sync=%llu pointer_repaired=%llu "
         "aliased=%llu pool=%d focused=%llu focus_attempts=%ld\n",
         boundary_states, perturbed_states, repaired_states, aliased_states,
         CASE_POOL_COUNT, focused_valid, focus_attempts);
#if !CASE_COVERAGE_ONLY
  if (random_valid < states) {
    printf("only %ld valid generated states after %ld attempts (cap %d per "
           "wanted state)\n", random_valid, attempts, MAX_ATTEMPT_FACTOR);
    printf("RESULT FAIL status=FAIL reason=not_enough_valid_states\n");
    return 1;
  }
#endif

  for (long line = 0; line < INDEX_DIRECTED_STATE_COUNT; line++) {
    long got = 0;
    long attempts = 0;
    while (got < 1 && attempts < DIRECTED_ATTEMPT_FACTOR) {
      uint64_t token = INDEX_DIRECTED_TAG
                       | ((uint64_t)(unsigned)line << 32)
                       | (uint64_t)(unsigned)attempts;
      attempts++;
      memset(&failure, 0, sizeof failure);
      int outcome = run_one(token, KIND_DIRECTED, &failure);
      if (outcome < 0)
        return report_comparison_failure(&failure, KIND_DIRECTED, line);
      if (outcome == 0) {
        invalid++;
        count_invalid(token);
        continue;
      }
      valid[KIND_DIRECTED]++;
      got++;
      commit_coverage(KIND_DIRECTED, token);
      note_index_exit_state();
    }
    if (got == 0 && INDEX_DIRECTED_STATE_COUNT > 0) {
      printf("index directed state line %ld never produced a valid state\n",
             line);
      printf("RESULT FAIL status=FAIL reason=directed_state_invalid\n");
      return 1;
    }
  }

  unsigned seen = 0;
  unsigned edges = 0;
  unsigned long long rarest = 0;
#if CASE_COVERAGE_ONLY
  coverage_failure(min_edge_states, &seen, &edges, &rarest);
  uint32_t jump_site = 0;
  for (int index = 0; index < CASE_EXIT_COUNT; index++) {
    if (case_exits[index].kind == EXIT_COMPUTED) {
      jump_site = case_exits[index].site;
      break;
    }
  }
  printf("JUMPCOVERAGE site=%06" PRIX32 " jump_targets=%u/%d "
         "outside_target_states=%llu/%llu states=%llu\n",
         jump_site, jump_targets_seen(), CASE_JUMP_TARGET_COUNT,
         g_outside_target_states, g_exit_states, valid[KIND_GENERATED]);
  return 0;
#else
  int coverage = coverage_failure(min_edge_states, &seen, &edges, &rarest);
  if (coverage) {
    printf("RESULT FAIL status=FAIL reason=%s\n",
           coverage == 2 ? "proof_contradicted" : "coverage");
    return 1;
  }
  printf("perturbed compared ordinary states=%llu, cut short by the "
         "perturbation budget or read set=%llu (at most 1 in %u)\n",
         g_perturbed_compared, g_perturbed_truncated, PERTURB_TRUNCATED_SHARE);
  if (g_perturbed_truncated * PERTURB_TRUNCATED_SHARE > g_perturbed_compared) {
    printf("RESULT FAIL status=FAIL reason=perturb_truncated\n");
    return 1;
  }
  for (int index = 0; index < CASE_COUNTER_COUNT; index++) {
    const struct verify_counter *counter = &case_counters[index];
    printf("counter d%u: the cap rewrote its low word to below 0x%X in %llu "
           "compared states (%llu of them tool directed lines that drew it "
           "above 0x%X); %u caller value(s) ran uncapped\n",
           (unsigned)counter->reg, COUNTER_CAP + 1u, g_counter_capped[index],
           g_counter_tool_capped[index], COUNTER_CAP,
           (unsigned)counter->values);
  }
#endif

  printf("RESULT PASS status=PASS valid=%llu focused=%llu directed=%llu invalid=%llu "
         "insns=%u insns_total=%d edges=%u edges_total=%d loops=%d "
         "rarest_edge=%llu min_edge=%llu exits=%u/%u exit_states=%llu "
         "jump_targets=%u/%d max_lump=%" PRId64
         " max_lump_from=%06" PRIX32 " max_lump_to=%06" PRIX32
         " zero_divisors=%u/%u divide_seeded=%llu unreachable=%u"
         " original_no_return=%llu perturbed=%llu perturb_truncated=%llu\n",
         valid[KIND_GENERATED], focused_valid, valid[KIND_DIRECTED], invalid, seen,
         CASE_INSN_COUNT, edges, CASE_EDGE_COUNT, CASE_LOOP_COUNT, rarest,
         min_edge_states, count_bits(g_exit_kinds_seen),
         count_bits(exit_kinds_total()), g_exit_states,
         jump_targets_seen(), CASE_JUMP_TARGET_COUNT,
         g_max_lump, g_max_lump_from, g_max_lump_to, zero_divisor_sites(),
         unproven_divides(), g_divide_seeded_states, unreachable_count(),
         original_no_return(), g_perturbed_compared, g_perturbed_truncated);
  return 0;
}
