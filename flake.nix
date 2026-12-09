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
            ] ++ extraPackages;
            # Test-oracle sources only. Neither is linked into the game binary.
            GPGX_SRC = gpgx;
            MUSASHI_SRC = musashi;
          };
      in {
        default = shellFor [ ];
        web = shellFor [ pkgs.emscripten pkgs.nodejs pkgs.llvm_22 pkgs.chromium ];
      });
    };
}
