{ lib, runCommand, runtimeShell, clang, libraries
, loader ? "$(cat $support/dynamic-linker)"
, runpath ? lib.makeLibraryPath libraries
, archives ? [ ]
}:

# Blood lets a package's C read headers only under the C compiler's own prefix, after following links, so the
# prefix holds copies of them.
runCommand "blood-cc" { } ''
  mkdir -p $out/bin $out/include $out/lib/clang
  support=${clang}/nix-support
  resources=$(${clang}/bin/clang -print-resource-dir)
  cp -rL --no-preserve=mode $resources $out/lib/clang/${lib.versions.major clang.version}
  cp -rL --no-preserve=mode ${lib.getDev clang.libc}/include/. $out/include/
  for headers in ${toString (map lib.getDev libraries)}; do
    if [ -d $headers/include ]; then cp -r --no-preserve=mode $headers/include/. $out/include/; fi
  done
  flags="$(sed 's/-resource-dir=[^ ]*//' $support/cc-cflags) $(cat $support/libc-crt1-cflags $support/cc-ldflags | tr '\n' ' ')"
  for library in ${toString (map lib.getLib libraries)}; do
    flags="$flags -L$library/lib"
  done
  cat > $out/bin/clang <<END
  #!${runtimeShell}
  exec ${clang.cc}/bin/clang $flags -resource-dir=$out/lib/clang/${lib.versions.major clang.version} -L${lib.getLib clang.libc}/lib \
    -Wl,-dynamic-linker=${loader} -Wl,-rpath,'${lib.escape [ "$" ] runpath}' ${toString (map (archive: "-Wl,${archive}") archives)} -isystem $out/include -I$out/include/freetype2 -I$out/include/harfbuzz \
    -DUI_LINUX_HAS_WGPU=1 -Wno-unused-command-line-argument "\$@"
  END
  sed -i 's/^  //' $out/bin/clang
  chmod +x $out/bin/clang
''
