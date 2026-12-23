{ lib, stdenv, fetchurl, fetchFromGitHub, patchelf, makeBinaryWrapper, clang, lld, git }:

let
  version = "0.0.19";
  archives = {
    x86_64-linux = {
      name = "linux-x86_64";
      sha256 = "1ed9c1a22f26a5de04901a0cd2ac4e5dc86fc74dc1151231d30cc01f88a1b9c8";
      cpu = "x86-64-v3";
    };
    aarch64-linux = {
      name = "linux-arm64";
      sha256 = "248d179c4d42c238a05ab8508b5de2c9ee32782290532274e8056393e46d1e90";
      cpu = "generic";
    };
  };
  archive = archives.${stdenv.hostPlatform.system};
in
stdenv.mkDerivation {
  pname = "blood";
  inherit version;
  src = fetchFromGitHub {
    owner = "anomalyco";
    repo = "blood";
    tag = "v${version}";
    hash = "sha256-fkkoHXXP4HP/PY4C1gzUXuVzPj5fdqMgUkXZyRf23iE=";
  };
  release = fetchurl {
    url = "https://github.com/anomalyco/blood/releases/download/v${version}/blood-${version}-${archive.name}.tar.gz";
    inherit (archive) sha256;
  };
  nativeBuildInputs = [ patchelf makeBinaryWrapper clang lld ];
  dontConfigure = true;
  # Blood seals its standard library against its own bytes, so nothing may change the program afterwards.
  dontStrip = true;
  dontPatchELF = true;
  buildPhase = ''
    runHook preBuild
    export HOME=$TMPDIR/home BLOOD_CC=${lib.getExe clang} BLOOD_JOBS=$NIX_BUILD_CORES BLOOD_CPU=${archive.cpu}
    mkdir -p $HOME release
    tar -xzf $release -C release blood share
    patchelf --set-interpreter "$(cat $NIX_CC/nix-support/dynamic-linker)" release/blood
    BLOOD_STD_STORE=0 release/blood build --std-store release/std-store
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    mkdir -p $out/lib $out/bin
    cp -r release $out/lib/blood
    makeWrapper $out/lib/blood/blood $out/bin/blood \
      --set-default BLOOD_CC ${lib.getExe clang} \
      --suffix PATH : ${lib.makeBinPath [ clang lld git ]}
    runHook postInstall
  '';
  meta = {
    description = "The Blood compiler";
    homepage = "https://github.com/anomalyco/blood";
    license = lib.licenses.mit;
    mainProgram = "blood";
    platforms = builtins.attrNames archives;
  };
}
