{
  description = "Ristar (Genesis) as a native program";

  inputs.nixpkgs.url = "nixpkgs";

  outputs = { nixpkgs, ... }:
    let
      forAll = f: nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ]
        (system: f nixpkgs.legacyPackages.${system});
    in {
      devShells = forAll (pkgs: let
        site = with pkgs; [ gnumake pkg-config python3 cargo rustc lld emscripten nodejs ];
        lint = with pkgs; [ cargo rustc lld clippy rustfmt clang-tools ruff ast-grep gnumake git python3 ];
        native = lint ++ [ pkgs.pkg-config pkgs.SDL2 ];
        shell = pkgs.mkShell.override { stdenv = pkgs.clangStdenv; };
      in {
        default = shell { packages = native; };
        # What the web page needs and nothing else: CI builds it in this shell.
        site = pkgs.mkShell { packages = site; };
        lint = pkgs.mkShell { packages = lint; };
        web = shell { packages = native ++ site ++ [ pkgs.chromium ]; };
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
