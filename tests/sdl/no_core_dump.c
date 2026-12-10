/* LD_PRELOAD library for the checks that crash the game on purpose: it makes
   the game process (any executable whose name starts with "ristar") not
   dumpable, so the kernel never hands its core to the system's crash
   handler. RLIMIT_CORE cannot do this: a core_pattern that pipes to a
   program ignores a zero limit. Every other process it is loaded into
   (bash, nix, weston) is left alone. */
#include <string.h>
#include <sys/prctl.h>
#include <unistd.h>

__attribute__((constructor)) static void no_core_dump(void)
{
  char exe[4096];
  ssize_t length = readlink("/proc/self/exe", exe, sizeof exe - 1);
  const char *name;

  if (length <= 0) return;
  exe[length] = 0;
  name = strrchr(exe, '/');
  name = name ? name + 1 : exe;
  if (!strncmp(name, "ristar", 6)) prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
}
