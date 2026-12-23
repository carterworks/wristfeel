{ pkgs, old }:

# What the Linux download is built with and what it holds. Nothing in it may need a newer glibc than the oldest
# Linux it is for, so the programs are linked against the libraries of a nixpkgs of that age, and the linker
# refuses what those do not have.
let
  inherit (pkgs) lib runCommand callPackage fetchurl fetchzip clang bintools wgpu-native;

  sdl = old.stdenv.mkDerivation rec {
    pname = "SDL2";
    version = "2.32.10";
    src = fetchurl {
      url = "https://github.com/libsdl-org/SDL/releases/download/release-${version}/SDL2-${version}.tar.gz";
      hash = "sha256-X1mTxTDwhFNcZaaHnpsmrUQRabPiXXidgyhwQKnKUWU=";
    };
    nativeBuildInputs = with old; [ cmake pkg-config wayland-scanner ];
    buildInputs = with old; [
      alsa-lib dbus libGL libdecor libdrm libpulseaudio libxkbcommon mesa pipewire udev wayland wayland-protocols
      xorg.libX11 xorg.libXScrnSaver xorg.libXcursor xorg.libXext xorg.libXfixes xorg.libXi xorg.libXrandr
    ];
    cmakeFlags = [ "-DSDL_STATIC=OFF" "-DSDL_TEST=OFF" "-DSDL2_DISABLE_SDL2MAIN=ON" "-DSDL_RPATH=OFF" ];
    # SDL looks for the rest of the desktop's libraries when it starts, so that a player needs only some of them.
    postFixup = ''
      patchelf --remove-rpath "$(readlink -f $out/lib/libSDL2-2.0.so.0)"
    '';
  };

  # The one from nixpkgs needs a new glibc. This is the same version.
  wgpu = fetchzip {
    url = "https://github.com/gfx-rs/wgpu-native/releases/download/v${wgpu-native.version}/wgpu-linux-x86_64-release.zip";
    hash = "sha256-/EJ6yy1PETqcny5d2ZM2ZJ5VgVTDvqGaSSmIvqamcwM=";
    stripRoot = false;
  };

  cc = callPackage ./blood-cc.nix {
    clang = clang.override {
      libc = old.glibc;
      bintools = bintools.override { libc = old.glibc; };
      gccForLibs = old.stdenv.cc.cc;
    };
    libraries = [ sdl wgpu ] ++ (with old; [
      wayland libxkbcommon xorg.libxcb freetype harfbuzz fontconfig dbus vulkan-loader
    ]);
    loader = "/lib64/ld-linux-x86-64.so.2";
    runpath = "$ORIGIN:$ORIGIN/lib";
    # Converts to half floats and back where the processor cannot. The libgcc of that age has no function for it.
    archives = [ "${pkgs.llvmPackages.compiler-rt}/lib/linux/libclang_rt.builtins-x86_64.a" ];
  };

  # The licence texts of what is inside the two libraries, and of the crates that wgpu-native has only on other
  # systems. A crate that carries no text says which licence it has; the texts of the others include that one.
  rust = file: hash: fetchurl {
    url = "https://raw.githubusercontent.com/rust-lang/rust/1.93.1/${file}";
    name = baseNameOf file;
    inherit hash;
  };
  # What the standard library of Rust contains besides the crates of wgpu-native.
  rustCrates = {
    "addr2line-0.25.1" = "sha256-G10wcyCzGB1teVTmY718d0qDi4Ig/gWTyG2fsJ9Ji0s=";
    "adler2-2.0.1" = "sha256-MgEZV5/K2cIYhPXEhh0WF00OBiUGJSZvUP5omDQKvvo=";
    "gimli-0.32.3" = "sha256-5im5uY7z3Yr+bKK9D4kwbOwW1D2QeImUW8XWaH8vE8c=";
    "miniz_oxide-0.8.9" = "sha256-H6dqLIb3BL2yItZpZfs9Yyac44UYuDywV1/KhV67YxY=";
    "object-0.37.3" = "sha256-/3YgHwMdiGPDiqf5Beyk9Tq7+hX2CdtCd9RM2JOPM/4=";
    "rustc-demangle-0.1.26" = "sha256-VvfZLKNCzqIqBvISHZRLT9gq9WmIwnCFJJVCD5YdSs4=";
  };
  rustCrate = crate: hash: fetchurl {
    url = "https://static.crates.io/crates/${lib.concatStringsSep "-" (lib.init (lib.splitString "-" crate))}/${crate}.crate";
    inherit hash;
  };
  notices = runCommand "ristar-linux-notices" { } ''
    title() { printf '\n%s\n%s\n%s\n\n' "$rule" "$1" "$rule"; }
    first_comment() { awk '/\/\*/ { on = 1 } on { print } on && /\*\// { exit }' "$1"; }
    rule=$(printf '=%.0s' {1..78})
    exec > $out

    tar -xzf ${sdl.src}
    cd SDL2-${sdl.version}
    title "SDL ${sdl.version} (libSDL2-2.0.so.0)"
    cat LICENSE.txt
    for part in src/hidapi/LICENSE-bsd.txt src/video/yuv2rgb/LICENSE; do title "SDL: $part"; cat $part; done
    for part in src/libm/e_atan2.c src/events/imKStoUCS.c src/video/x11/edid-parse.c src/render/software/SDL_rotate.c \
        src/video/khronos/{EGL/egl.h,GLES2/gl2.h,vulkan/vulkan_core.h}; do
      title "SDL: $part"
      first_comment $part
    done
    for part in wayland-protocols/*.xml; do
      title "SDL: $part"
      sed -n '/<copyright>/,/<\/copyright>/p' $part
    done
    cd ..

    title "wgpu-native ${wgpu-native.version} (libwgpu_native.so)"
    cat ${wgpu-native.src}/LICENSE.MIT ${wgpu-native.src}/ffi/webgpu-headers/LICENSE
    crates() {
      for crate in "$@"; do
        title "wgpu-native: $(basename $crate)"
        sed -n '/^\(authors\|license\|repository\) = /p' $crate/Cargo.toml
        find -L $crate -maxdepth 1 -type f \( -iname '*licen*' -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' \) \
          | sort | while read -r file; do echo; cat "$file"; done
      done
    }
    crates ${wgpu-native.cargoDeps}/source-registry-0/*

    title "wgpu-native: the standard library of Rust 1.93.1"
    cat ${rust "LICENSE-MIT" "sha256-txvUOgacoGQans/lhcp7PFO1zBYI+LaDIRaGmOKLXqE="} ${rust "library/compiler-builtins/LICENSE.txt" "sha256-q27sbK8PpXdeQRx6i8akXE7ylWsJgLFXq3T8XNYqkos="}
    for crate in ${toString (lib.mapAttrsToList rustCrate rustCrates)}; do tar -xzf $crate; done
    crates ${toString (lib.attrNames rustCrates)}
  '';
in
{
  LINUX_CC = "${cc}/bin/clang";
  LINUX_LIBRARIES = "${sdl}/lib/libSDL2-2.0.so.0 ${wgpu}/lib/libwgpu_native.so";
  LINUX_NOTICES = notices;
}
