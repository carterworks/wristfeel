#include "m68k.h"
#include "m68k_hand.h"

#define TRANSLATED "original.c"
#if __has_include(TRANSLATED)
#pragma clang diagnostic ignored "-Wunused-label"
#pragma clang diagnostic ignored "-Wunused-parameter"
#define void static void
#define verify_leaf_original_insn quiet_boundary
#include TRANSLATED
#undef void
static void quiet_boundary(struct cpu *cpu, uint32_t pc) { (void)cpu; (void)pc; }
#define BODY(cpu) orig_0C9D4A(cpu)
#else
#define BODY(cpu) ((void)(cpu))
#endif

void hand_0C9D4A(struct cpu *c)
{
  SYNC(0x0C9D4A);
  BODY(c);
}
