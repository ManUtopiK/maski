{
  description = "maski — Interactive TUI for mask";

  nixConfig = {
    extra-substituters = [ "https://maski.cachix.org" ];
    extra-trusted-public-keys = [ "maski.cachix.org-1:D5Ok9Mln7WxD7vm5ADYL92kTlrN6tB1y1V5Yq2UGmUw=" ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    # Pinned to the last C release: md4x was ported to Zig in v0.0.27, which
    # removed the C sources build.rs compiles. Keep vendor/md4x on the same tag.
    md4x = {
      url = "github:unjs/md4x/v0.0.26";
      flake = false;
    };
  };

  outputs = { self, nixpkgs, md4x }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          # Linux links statically against musl so the runtime closure is the
          # binary alone: consumers that take this flake as an input without
          # `follows` on nixpkgs would otherwise pull a second glibc and gcc-lib
          # into their system next to NixOS's own. pkgsStatic is not supported
          # on Darwin, which keeps the regular toolchain.
          buildPkgs = if pkgs.stdenv.hostPlatform.isLinux then pkgs.pkgsStatic else pkgs;
        in
        {
          default = buildPkgs.rustPlatform.buildRustPackage {
            pname = "maski";
            version = "0.3.1";
            # Only what the crate compiles. `./.` hashed the whole flake tree,
            # which is not the same everywhere: some machines fetch the
            # `vendor/md4x` submodule as an empty directory, others leave it
            # out, so the path CI pushed did not always match the one a
            # consumer evaluated, and that consumer compiled from source.
            # vendor/ is rebuilt from the md4x input in postUnpack.
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./build.rs ./src ];
            };

            postUnpack = ''
              rm -rf $sourceRoot/vendor/md4x
              mkdir -p $sourceRoot/vendor
              cp -r ${md4x} $sourceRoot/vendor/md4x
            '';

            # Vendor straight from the lockfile so the hash never goes stale on
            # a version bump (a hardcoded cargoHash must be regenerated every time
            # Cargo.lock changes).
            cargoLock.lockFile = ./Cargo.lock;

            meta = {
              description = "Interactive TUI for mask — browse and run maskfile commands with fuzzy search";
              homepage = "https://github.com/ManUtopiK/maski";
              license = pkgs.lib.licenses.mit;
              mainProgram = "maski";
            };
          };
        }
      );
    };
}
