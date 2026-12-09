#include "bus.h"
#include "m68k.h"
#include "run.h"

int main(int argc, char **argv)
{
  struct run_options options;

  if (!run_parse_args(argc, argv, &options)) return 2;
  if (!run_begin(&options)) return 2;

  m68k_reset(&g_cpu);
  g_cpu.a[7] = rd32(0);
  g_cpu.pc = rd32(4) & 0xFFFFFF;

  m68k_run(&g_cpu);
}
