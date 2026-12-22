{
  description = "Ristar (Genesis) decompilation: toolchain, test oracles and build environment";

  inputs = {
    nixpkgs.url = "nixpkgs";
    gpgx = {
      url = "github:libretro/Genesis-Plus-GX/099c962e7374eb84cae9bba180c9e0e49e767b40";
      flake = false;
    };
    musashi = {
      url = "github:kstenerud/Musashi";
      flake = false;
    };
  };

  outputs = { self, nixpkgs, gpgx, musashi }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in {
      devShells = forAll (pkgs: let
        shellFor = extraPackages:
          (pkgs.mkShell.override { stdenv = pkgs.clangStdenv; }) {
            packages = [
              pkgs.gnumake
              pkgs.pkg-config
              pkgs.SDL2
              pkgs.ffmpeg
              (pkgs.python3.withPackages (p: [ p.pillow p.numpy ]))
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              pkgs.lld
              pkgs.uv
            ] ++ extraPackages;
            # Test-oracle sources only. Neither is linked into the game binary.
            GPGX_SRC = gpgx;
            MUSASHI_SRC = musashi;
            # A headless compositor (with Xwayland) for check-play; an env var rather than a
            # package so it adds nothing to PATH or the build environment of every shell.
            RISTAR_WESTON = "${pkgs.weston}/bin/weston";
          };
      in {
        default = shellFor [ ];
        # What `./dev web-site` needs and nothing else: CI builds the page in it.
        site = pkgs.mkShell {
          packages = [ pkgs.gnumake pkgs.pkg-config pkgs.python3 pkgs.cargo pkgs.rustc pkgs.lld pkgs.emscripten pkgs.nodejs ];
        };
        web = shellFor [ pkgs.emscripten pkgs.nodejs pkgs.llvm_22 pkgs.chromium ];
      });

      # The game needs the checkout's rom/ and build/, which never enter the store,
      # so the app runs ./play from the directory nix run was started in.
      apps = forAll (pkgs: {
        default = {
          type = "app";
          meta.description = "Build if needed and play Ristar (runs ./play in the checkout)";
          program = toString (pkgs.writeShellScript "ristar-play" ''
            if [ ! -x ./play ] || [ ! -f ./flake.nix ]; then
              echo "nix run: start it from the root of the Ristar checkout; it runs ./play there" >&2
              exit 2
            fi
            exec ./play "$@"
          '');
        };
      });
    };
}
