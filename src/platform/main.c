#include "bus.h"
#include "m68k.h"
#include "platform.h"
#include "run.h"
#include "session.h"
#include "trap_report.h"

#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv)
{
  struct run_options options;

  if (plat_audio_probe_entry) plat_audio_probe_entry(argc, argv);
  if (plat_interactive) {
    plat_session = &session_hooks;
    session_guard();
  }
  if (!run_parse_args(argc, argv, &options))
    session_exit(SESSION_EXIT_START_FAILED, "bad command line (the option list is above)");
  if (!run_begin(&options)) exit(SESSION_EXIT_START_FAILED);
  trap_report_begin(options.movie, options.out);

  m68k_reset(&g_cpu);
  g_cpu.a[7] = rd32(0);
  g_cpu.pc = rd32(4) & 0xFFFFFF;

  m68k_run(&g_cpu);
}
