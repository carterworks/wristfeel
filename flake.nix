{
  description = "Ristar (Genesis) as a native program";

  inputs = {
    nixpkgs.url = "nixpkgs";
    # The Linux download runs where glibc is 2.34 or newer, because this has glibc 2.34.
    nixpkgs-glibc-2-34.url = "github:NixOS/nixpkgs/nixos-22.05";
  };

  outputs = { nixpkgs, nixpkgs-glibc-2-34, ... }:
    let
      forAll = f: nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ]
        (system: f nixpkgs.legacyPackages.${system});
      blood = pkgs: pkgs.callPackage ./tools/nix/blood.nix { };
      bloodPackages = pkgs: pkgs.callPackage ./tools/nix/blood-packages.nix { blood = blood pkgs; };
      bloodCc = pkgs: pkgs.callPackage ./tools/nix/blood-cc.nix {
        libraries = with pkgs; [
          SDL2 wgpu-native wayland libxkbcommon libxcb freetype harfbuzz fontconfig dbus vulkan-loader
        ];
      };
    in {
      packages = forAll (pkgs: { blood = blood pkgs; });
      devShells = forAll (pkgs: let
        shell = packages: variables: pkgs.mkShellNoCC (variables // {
          packages = [ (blood pkgs) (bloodCc pkgs) pkgs.lld pkgs.llvm pkgs.gnumake pkgs.git pkgs.util-linux pkgs.dbus pkgs.ast-grep ] ++ packages;
          BLOOD_CC = "${bloodCc pkgs}/bin/clang";
          BLOOD_PKG_OFFICIAL_REPO = "${bloodPackages pkgs}";
        });
        linuxDownload = import ./tools/nix/linux-download.nix {
          inherit pkgs;
          old = nixpkgs-glibc-2-34.legacyPackages.${pkgs.stdenv.hostPlatform.system};
        };
      in {
        default = shell [ ] { };
        web = shell [ pkgs.chromium ] { };
        download = shell [ ] linuxDownload;
        test = shell [ pkgs.chromium ] linuxDownload;
      });

      # rom/ and build/ never enter the nix store, so `nix run` plays from the checkout it is started in.
      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = toString (pkgs.writeShellScript "ristar-play" ''exec ./play "$@"'');
        };
      });
    };
}
