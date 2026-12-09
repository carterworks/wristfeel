#include "bus.h"
#include "m68k.h"
#include "run.h"

#include <string.h>

static int take_trace_cycles(int *argc, char **argv)
{
  int found = 0;
  int out = 1;
  for (int i = 1; i < *argc; i++) {
    if (!strcmp(argv[i], "--trace-cycles")) {
      found = 1;
      continue;
    }
    argv[out++] = argv[i];
  }
  *argc = out;
  return found;
}

int main(int argc, char **argv)
{
  struct run_options options;

  m68k_trace_cycles = take_trace_cycles(&argc, argv);
  if (!run_parse_args(argc, argv, &options)) return 2;
  if (!run_begin(&options)) return 2;

#ifdef M68K_TRACE
  m68k_stack_begin(&options);
#endif
  m68k_reset(&g_cpu);
  g_cpu.a[7] = rd32(0);
  g_cpu.pc = rd32(4) & 0xFFFFFF;

  m68k_run(&g_cpu);
}
