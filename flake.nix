{
  description = "Orgarium, an editor for Org notes";

  nixConfig = {
    extra-substituters = [ "https://andyp1xe1.cachix.org" ];
    extra-trusted-public-keys = [
      "andyp1xe1.cachix.org-1:6RggMVk93ov0Qw1MlaPtFsRJGokYov3dH854SuJowJQ="
    ];
  };

  # Unstable, for the Rust that CI builds with.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      forAll =
        f:
        nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (
          system: f nixpkgs.legacyPackages.${system}
        );
    in
    {
      packages = forAll (pkgs: rec {
        orgarium = pkgs.callPackage ./packaging/nix/package.nix { };
        default = orgarium;
      });

      overlays.default = final: _: {
        orgarium = final.callPackage ./packaging/nix/package.nix { };
      };

      devShells = forAll (
        pkgs:
        let
          orgarium = self.packages.${pkgs.stdenv.hostPlatform.system}.orgarium;
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ orgarium ];
            packages = with pkgs; [
              clippy
              rustfmt
              # tools/ui and make look: a display, input, and capture with x11grab.
              xvfb
              python3
              ffmpeg-full
            ];
            # libXtst for tools/xin.py, which loads it through ctypes.
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (orgarium.runtimeLibs ++ [ pkgs.libxtst ]);
            # The software Vulkan driver tools/xvfb.sh runs the app with; not VK_ICD_FILENAMES,
            # which would put `cargo run` on it too.
            XVFB_LVP_ICD = "${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.${pkgs.stdenv.hostPlatform.uname.processor}.json";
          };
        }
      );
    };
}
