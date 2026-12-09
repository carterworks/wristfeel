#include <stdint.h>

struct cpu;

void m68k_record_enter(uint32_t pc, struct cpu *c)
{
  (void)pc;
  (void)c;
}

void m68k_record_leave(uint32_t pc, struct cpu *c)
{
  (void)pc;
  (void)c;
}
