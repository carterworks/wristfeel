#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "bus.h"
#include "hw.h"
#include "m68k.h"
#include "run.h"
#include "trace.h"

#include MUSASHI_HEADER

struct cpu g_cpu;
struct trace m68k_trace_state;

const struct m68k_func m68k_functab[] = { { 0, NULL } };
const unsigned m68k_functab_len = 0;

static uint8_t cycles_table[0x10000];

static int cycle_stats;
static uint64_t stat_instructions;
static int64_t stat_charged_cpu;
static int64_t stat_table_cpu;
static uint64_t stat_count[0x10000];
static int64_t stat_diff[0x10000];
static uint16_t stat_ext[0x10000][2];

static unsigned long irq_accepted;
static unsigned long irq_between;
static unsigned long irq_inside;
static unsigned long irq_serial;
static int64_t irq_entry_clocks;
static int64_t irq_deducted_clocks;
static uint32_t call_pc;

static int hook_seen;
static uint32_t hook_pc;
static uint16_t hook_opcode;
static int trace_cycles;

static void print_cycle_stats(void)
{
  fprintf(stderr,
          "RIG cycle stats: instructions=%llu charged_cpu_cycles=%lld "
          "table_cpu_cycles=%lld charged_master_clocks=%lld\n",
          (unsigned long long)stat_instructions, (long long)stat_charged_cpu,
          (long long)stat_table_cpu,
          (long long)(stat_charged_cpu * MCLK_PER_CPU_CYCLE));
  fprintf(stderr,
          "RIG interrupts: accepted=%lu between_instructions=%lu "
          "inside_instruction=%lu entry_charge_cpu_cycles=%lld "
          "deducted_from_returns_cpu_cycles=%lld\n",
          irq_accepted, irq_between, irq_inside,
          (long long)(irq_entry_clocks / MCLK_PER_CPU_CYCLE),
          (long long)(irq_deducted_clocks / MCLK_PER_CPU_CYCLE));

  int top[15];
  int n = 0;
  for (unsigned op = 0; op < 0x10000; op++) {
    if (stat_count[op] == 0) continue;
    int64_t diff = stat_diff[op];
    int pos = n;
    if (pos == 15) {
      if (diff <= stat_diff[top[14]]) continue;
      pos = 14;
    }
    while (pos > 0 && stat_diff[top[pos - 1]] < diff) {
      if (pos < 15) top[pos] = top[pos - 1];
      pos--;
    }
    top[pos] = (int)op;
    if (n < 15) n++;
  }

  fprintf(stderr, "RIG cycle stats: largest used-table differences\n");
  for (int i = 0; i < n; i++) {
    unsigned op = (unsigned)top[i];
    unsigned char bytes[16] = {
      (unsigned char)(op >> 8), (unsigned char)op,
      (unsigned char)(stat_ext[op][0] >> 8), (unsigned char)stat_ext[op][0],
      (unsigned char)(stat_ext[op][1] >> 8), (unsigned char)stat_ext[op][1]
    };
    char text[64];
    m68k_disassemble_raw(text, 0, bytes, NULL, M68K_CPU_TYPE_68000);
    fprintf(stderr, "  %04X %-32s count=%llu diff=%+lld\n", op, text,
            (unsigned long long)stat_count[op], (long long)stat_diff[op]);
  }
}

static _Noreturn void rig_unreachable(const char *name)
{
  fprintf(stderr, "RIG: %s must never be called\n", name);
  exit(4);
}

void m68k_set_sr(struct cpu *c, uint16_t sr)
{
  (void)c;
  (void)sr;
  rig_unreachable("m68k_set_sr");
}

void m68k_sync(struct cpu *c, uint32_t pc)
{
  (void)c;
  (void)pc;
  rig_unreachable("m68k_sync");
}

void m68k_irq(struct cpu *c, uint32_t ret_pc)
{
  (void)c;
  (void)ret_pc;
  rig_unreachable("m68k_irq");
}

void m68k_jump(struct cpu *c)
{
  (void)c;
  rig_unreachable("m68k_jump");
}

_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason)
{
  (void)c;
  fprintf(stderr, "RIG: m68k_trap at %06X: %s\n", pc & 0xFFFFFF, reason);
  exit(4);
}

_Noreturn void m68k_trap_unknown(struct cpu *c)
{
  fprintf(stderr, "RIG: m68k_jump to unknown target %06X\n", c->pc & 0xFFFFFF);
  exit(4);
}

void m68k_trace(struct cpu *c, uint32_t pc)
{
  (void)c;
  (void)pc;
  rig_unreachable("m68k_trace");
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
  return rd16(address);
}

unsigned int m68k_read_immediate_32(unsigned int address)
{
  return rd32(address);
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
  return rd8(address);
}

unsigned int m68k_read_disassembler_16(unsigned int address)
{
  return rd16(address);
}

unsigned int m68k_read_disassembler_32(unsigned int address)
{
  return rd32(address);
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
  wr16(address + 2, (uint16_t)value);
  wr16(address, (uint16_t)(value >> 16));
}

static void save_musashi_state(void)
{
  for (int i = 0; i < 8; i++)
    g_cpu.d[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_D0 + i));
  for (int i = 0; i < 8; i++)
    g_cpu.a[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_A0 + i));
  g_cpu.pc = m68k_get_reg(NULL, M68K_REG_PC);
  uint16_t sr = (uint16_t)m68k_get_reg(NULL, M68K_REG_SR);
  g_cpu.s = (uint8_t)((sr >> 13) & 1);
  g_cpu.imask = (uint8_t)((sr >> 8) & 7);
  m68k_set_ccr(&g_cpu, sr);
}

/* src/platform/trace.h is the game's file and trace_step() has no time
   parameter, so with --trace-cycles the rig writes the record itself in exactly
   the same format and mixes the time into the hash after the SR, so that a
   time-only difference makes the chunk hashes differ too. */
static void trace_current(uint32_t pc)
{
  uint32_t d[8], a[8];
  for (int i = 0; i < 8; i++)
    d[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_D0 + i));
  for (int i = 0; i < 8; i++)
    a[i] = m68k_get_reg(NULL, (m68k_register_t)(M68K_REG_A0 + i));
  uint16_t sr = (uint16_t)m68k_get_reg(NULL, M68K_REG_SR);

  if (!trace_cycles) {
    trace_step(&m68k_trace_state, pc, d, a, sr);
    return;
  }

  struct trace *t = &m68k_trace_state;
  /* The hook runs before the instruction, and an interrupt taken before it has
     already charged its 44 CPU cycles in rig_int_ack, so g_cpu.cycles here is
     the platform's "now" for the instruction's first bus access. */
  uint64_t now = (uint64_t)g_cpu.cycles;
  if (t->dump_file && t->index >= t->dump_from && t->index < t->dump_from + t->dump_count) {
    fprintf(t->dump_file, "%llu %06X %04X", (unsigned long long)t->index, pc, sr);
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", d[i]);
    for (int i = 0; i < 8; i++) fprintf(t->dump_file, " %08X", a[i]);
    fprintf(t->dump_file, " %llu\n", (unsigned long long)now);
  }
  trace_hash_u32(t, pc);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, d[i]);
  for (int i = 0; i < 8; i++) trace_hash_u32(t, a[i]);
  trace_hash_u16(t, sr);
  trace_hash_u32(t, (uint32_t)now);
  trace_hash_u32(t, (uint32_t)(now >> 32));
  t->index++;
  if (t->hash_file && t->index % 65536 == 0)
    fprintf(t->hash_file, "%llu %016llx\n", (unsigned long long)(t->index / 65536 - 1),
            (unsigned long long)t->hash);
}

static uint16_t fetch_word(uint32_t pc)
{
  if (pc < 0x400000)
    return (uint16_t)(((pc < rom_size ? rom[pc] : 0xFF) << 8) |
                      (pc + 1 < rom_size ? rom[pc + 1] : 0xFF));
  if (pc >= 0xE00000)
    return (uint16_t)((ram[pc & 0xFFFF] << 8) | ram[(pc + 1) & 0xFFFF]);
  return 0xFFFF;
}

/* Musashi enters a pending interrupt before this hook: either at the top of
   m68k_execute or inside an SR-writing instruction. The hook therefore sees the
   handler's first instruction with the new SR and A7, i.e. the instruction that
   really runs. Recording before m68k_execute would instead record the interrupted
   instruction and skip the handler's first one. */
static void rig_instruction_hook(unsigned int pc)
{
  hook_seen = 1;
  hook_pc = pc & 0xFFFFFF;
  hook_opcode = fetch_word(hook_pc);
  if (hook_opcode == 0x4E72 || cycles_table[hook_opcode] == 0) {
    fprintf(stderr, "RIG: unsupported opcode %04X at %06X\n", hook_opcode, hook_pc);
    exit(4);
  }
  if (m68k_trace_state.hash_file || m68k_trace_state.dump_file) trace_current(hook_pc);
}

static int load_cycles(const char *path)
{
  FILE *f = fopen(path, "rb");
  if (!f) {
    fprintf(stderr, "RIG: cannot read cycle table %s\n", path);
    return 0;
  }
  size_t n = fread(cycles_table, 1, sizeof cycles_table, f);
  fclose(f);
  if (n != sizeof cycles_table) {
    fprintf(stderr, "RIG: cycle table %s has %zu bytes, want %zu\n", path, n,
            sizeof cycles_table);
    return 0;
  }
  return 1;
}

static int rig_int_ack(int level)
{
  hw_irq_ack(&g_cpu, level);
  g_cpu.cycles += 44 * MCLK_PER_CPU_CYCLE;
  irq_accepted++;
  irq_serial++;
  irq_entry_clocks += 44 * MCLK_PER_CPU_CYCLE;
  uint32_t pc = (uint32_t)m68k_get_reg(NULL, M68K_REG_PC) & 0xFFFFFF;
  if (pc == call_pc) irq_between++;
  else irq_inside++;
  return M68K_INT_ACK_AUTOVECTOR;
}

int main(int argc, char **argv)
{
  const char *cycle_path = NULL;
  char **args = calloc((size_t)argc + 1, sizeof *args);
  if (!args) return 2;

  int nargs = 0;
  for (int i = 0; i < argc; i++) {
    if (!strcmp(argv[i], "--cycles")) {
      if (i + 1 >= argc) {
        fprintf(stderr, "RIG: --cycles needs a file\n");
        return 2;
      }
      cycle_path = argv[++i];
      continue;
    }
    if (!strcmp(argv[i], "--trace-cycles")) {
      trace_cycles = 1;
      continue;
    }
    args[nargs++] = argv[i];
  }
  if (!cycle_path) {
    fprintf(stderr, "RIG: --cycles FILE is required\n");
    return 2;
  }
  if (!load_cycles(cycle_path)) return 2;

  struct run_options options;
  if (!run_parse_args(nargs, args, &options)) return 2;
  free(args);

  if (!run_begin(&options)) return 2;

  if (getenv("RIG_CYCLE_STATS")) {
    cycle_stats = 1;
    atexit(print_cycle_stats);
  }

  m68k_init();
  m68k_set_cpu_type(M68K_CPU_TYPE_68000);
  m68k_set_int_ack_callback(rig_int_ack);
  m68k_pulse_reset();
  /* Musashi charges the 40-cycle reset exception to the next m68k_execute(), which
     would run nothing; eat it so the first instruction starts at cycle 0 like the game. */
  m68k_execute(1);
  m68k_set_instr_hook_callback(rig_instruction_hook);

  const int debug = getenv("RIG_DEBUG") != NULL;
  unsigned debug_frame = hw_frame;
  unsigned level_given = 0;

  for (;;) {
    if (g_cpu.cycles >= g_cpu.cycle_end) {
      save_musashi_state();
      hw_sync(&g_cpu);
      if (debug && hw_frame != debug_frame) {
        debug_frame = hw_frame;
        fprintf(stderr, "RIG: frame %u pc %06X\n", hw_frame,
                (unsigned)(m68k_get_reg(NULL, M68K_REG_PC) & 0xFFFFFF));
      }
      if (g_cpu.irq != (uint8_t)level_given) {
        level_given = g_cpu.irq;
        m68k_set_irq(level_given);
      }
    }

    uint32_t pc = (uint32_t)m68k_get_reg(NULL, M68K_REG_PC) & 0xFFFFFF;

    call_pc = pc;
    hook_seen = 0;
    unsigned long acks_before = irq_serial;
    int used = m68k_execute(1);
    uint32_t ipc = hook_seen ? hook_pc : pc;
    uint16_t opcode = hook_seen ? hook_opcode : fetch_word(ipc);
    if (!hook_seen && (opcode == 0x4E72 || cycles_table[opcode] == 0)) {
      fprintf(stderr, "RIG: unsupported opcode %04X at %06X\n", opcode, ipc);
      return 4;
    }
    unsigned long acks = irq_serial - acks_before;
    if (acks) {
      /* The return value includes Musashi's 44-cycle interrupt entry, which the
         acknowledge callback has already charged; only the instruction is left. */
      used -= (int)(44 * acks);
      irq_deducted_clocks += (int64_t)(44 * acks) * MCLK_PER_CPU_CYCLE;
    }
    g_cpu.cycles += (int64_t)used * MCLK_PER_CPU_CYCLE;

    if (cycle_stats) {
      if (stat_count[opcode] == 0) {
        stat_ext[opcode][0] = fetch_word(ipc + 2);
        stat_ext[opcode][1] = fetch_word(ipc + 4);
      }
      stat_instructions++;
      stat_charged_cpu += used;
      stat_table_cpu += cycles_table[opcode];
      stat_count[opcode]++;
      stat_diff[opcode] += (int64_t)used - cycles_table[opcode];
    }

    if (g_cpu.irq != (uint8_t)level_given) {
      level_given = g_cpu.irq;
      m68k_set_irq(level_given);
    }
  }
}
