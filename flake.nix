{
  description = "Ristar (Genesis) as a native program";

  inputs.nixpkgs.url = "nixpkgs";

  outputs = { nixpkgs, ... }:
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
        shell = packages: pkgs.mkShellNoCC {
          packages = [ (blood pkgs) (bloodCc pkgs) pkgs.lld pkgs.llvm pkgs.gnumake pkgs.git pkgs.util-linux pkgs.ast-grep ] ++ packages;
          BLOOD_CC = "${bloodCc pkgs}/bin/clang";
          BLOOD_PKG_OFFICIAL_REPO = "${bloodPackages pkgs}";
        };
      in {
        default = shell [ ];
        web = shell [ pkgs.nodejs pkgs.chromium ];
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
