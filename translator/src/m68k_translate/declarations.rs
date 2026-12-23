//! What the translated functions need to know about the platform. Only what every instruction goes through is C;
//! the rest are calls to Rust.

/// `struct cpu` is `Cpu` in src/platform/cpu.rs, and the functions are those of m68k.rs and timing_exports.rs beside it.
pub const PROCESSOR: &str = "\
#include <stdint.h>
#include <string.h>

struct cpu {
  uint32_t d[8], a[8];
  uint32_t pc;
  uint32_t usp;
  uint8_t x, n, z, v, c;
  uint8_t imask;
  uint8_t s;
  uint8_t irq;
  int64_t cycles, cycle_end;
  int64_t pending;
  int64_t refresh_deadline;
  uint32_t insn_pc;
  uint32_t jump_from;
  uint8_t jump_kind;
};

typedef void m68k_fn(struct cpu *c);
struct m68k_func {
  uint32_t addr;
  m68k_fn *fn;
};

__attribute__((warn_unused_result)) int m68k_sync(struct cpu *c, uint32_t pc);
__attribute__((warn_unused_result)) int m68k_irq_in_insn(struct cpu *c, uint32_t ret_pc);
m68k_fn *m68k_jump_target(struct cpu *c);
void m68k_jump(struct cpu *c);
int m68k_resume(struct cpu *c);
_Noreturn void m68k_trap(struct cpu *c, uint32_t pc, const char *reason);
void m68k_set_sr(struct cpu *c, uint16_t sr);
int64_t m68k_mulu_extra_cycles(uint16_t factor);
int64_t m68k_muls_extra_cycles(uint16_t factor);
int64_t m68k_divu_cycles(uint32_t dividend, uint16_t divisor);
int64_t m68k_divs_cycles(uint32_t dividend, uint16_t divisor);

static inline uint16_t m68k_get_sr(const struct cpu *c)
{
  return (uint16_t)((c->s << 13) | (c->imask << 8) | (c->x << 4) | (c->n << 3) | (c->z << 2) |
                    (c->v << 1) | c->c);
}

static inline void m68k_refresh_skip(struct cpu *c, int64_t busy_mclk)
{
  if (c->cycles + busy_mclk >= c->refresh_deadline) c->refresh_deadline += 128 * 7;
}

static inline int m68k_slot_popped(const struct cpu *c, uint32_t slot)
{
  return (c->a[7] & 0xFFFFFFu) > (slot & 0xFFFFFFu);
}
";

/// The start of every instruction.
pub const INSTRUCTION: &str = "
#define INSN(pc_, cost_)                                          \\
  do {                                                            \\
    c->cycles += c->pending;                                      \\
    c->pending = 0;                                               \\
    if (c->cycles >= c->cycle_end && m68k_sync(c, (pc_))) return; \\
    c->insn_pc = (pc_);                                           \\
    c->pending = (cost_);                                         \\
  } while (0);
";

/// As src/platform/bus.rs has it. The devices are Rust.
pub const MEMORY: &str = "
extern uint8_t rom[0x400000];
extern uint32_t rom_size;
extern uint8_t ram[0x10000];

uint8_t io_read8(uint32_t addr);
uint16_t io_read16(uint32_t addr);
void io_write8(uint32_t addr, uint8_t value);
void io_write16(uint32_t addr, uint16_t value);

static inline uint8_t rd8(uint32_t addr)
{
  addr &= 0xFFFFFF;
  if (addr < 0x400000) return addr < rom_size ? rom[addr] : 0xFF;
  if (addr >= 0xE00000) return ram[addr & 0xFFFF];
  if (addr >= 0xA00000) return io_read8(addr);
  return 0xFF;
}

static inline uint16_t rd16(uint32_t addr)
{
  addr &= 0xFFFFFF;
  if (addr >= 0xE00000) return (uint16_t)((ram[addr & 0xFFFF] << 8) | ram[(addr + 1) & 0xFFFF]);
  if (addr < 0x400000) return (uint16_t)((rd8(addr) << 8) | rd8(addr + 1));
  if (addr < 0xA00000) return 0xFFFF;
  return io_read16(addr);
}

static inline uint32_t rd32(uint32_t addr) { return ((uint32_t)rd16(addr) << 16) | rd16(addr + 2); }

static inline void wr8(uint32_t addr, uint8_t value)
{
  addr &= 0xFFFFFF;
  if (addr >= 0xE00000) {
    ram[addr & 0xFFFF] = value;
  } else if (addr >= 0xA00000) {
    io_write8(addr, value);
  }
}

static inline void wr16(uint32_t addr, uint16_t value)
{
  addr &= 0xFFFFFF;
  if (addr >= 0xE00000) {
    ram[addr & 0xFFFF] = (uint8_t)(value >> 8);
    ram[(addr + 1) & 0xFFFF] = (uint8_t)value;
  } else if (addr >= 0xA00000) {
    io_write16(addr, value);
  }
}

static inline void wr32(uint32_t addr, uint32_t value)
{
  wr16(addr, (uint16_t)(value >> 16));
  wr16(addr + 2, (uint16_t)value);
}
";
