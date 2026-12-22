#include "platform.h"

_Noreturn void ristar_main(void);

int main(int argc, char **argv)
{
  if (plat_audio_probe_entry) plat_audio_probe_entry(argc, argv);
  ristar_main();
}
