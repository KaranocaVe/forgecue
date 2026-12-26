{
  description = "ForgeCue — unified multi-source developer notification CLI and native Linux desktop apps (GNOME & KDE Plasma 6)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;

      workspaceManifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      version = workspaceManifest.workspace.package.version;

      gnomeManifest = builtins.fromTOML (builtins.readFile ./apps/linux-gnome/Cargo.toml);
      gnomeVersion = gnomeManifest.package.version;

      mkPackages =
        pkgs:
        let
          inherit (pkgs) lib stdenv;

          workspaceSrc = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
              ./benchmarks
              ./LICENSE
              ./THIRD_PARTY_NOTICES.md
            ];
          };

          gnomeSrc = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
              ./benchmarks
              ./apps/linux-gnome
              ./LICENSE
              ./THIRD_PARTY_NOTICES.md
            ];
          };

          kdeSrc = lib.fileset.toSource {
            root = ./apps/linux-kde;
            fileset = ./apps/linux-kde;
          };

          commonMeta = {
            homepage = "https://github.com/KaranocaVe/forgecue";
            license = lib.licenses.mit;
            platforms = supportedSystems;
          };

          forgecue-cli = pkgs.rustPlatform.buildRustPackage {
            pname = "forgecue-cli";
            inherit version;
            src = workspaceSrc;

            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [
              "-p"
              "forgecue-cli"
            ];
            cargoTestFlags = [
              "-p"
              "forgecue-cli"
            ];

            nativeBuildInputs = [
              pkgs.cmake
              pkgs.pkg-config
              pkgs.installShellFiles
            ];

            buildInputs = [
              pkgs.sqlite
            ];

            dontUseCmakeConfigure = true;
            preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
            preCheck = ''
              unset AWS_LC_SYS_USE_SYSTEM
              export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
              export HOME="$TMPDIR"
              export XDG_CONFIG_HOME="$TMPDIR/.config"
              export XDG_DATA_HOME="$TMPDIR/.local/share"
              export XDG_CACHE_HOME="$TMPDIR/.cache"
            '';

            postInstall =
              lib.optionalString (stdenv.buildPlatform.canExecute stdenv.hostPlatform) ''
                installShellCompletion --cmd forgecue \
                  --bash <("$out/bin/forgecue" completions bash) \
                  --zsh <("$out/bin/forgecue" completions zsh) \
                  --fish <("$out/bin/forgecue" completions fish)
              ''
              + ''
                install -Dm644 LICENSE "$out/share/licenses/forgecue-cli/LICENSE"
                install -Dm644 THIRD_PARTY_NOTICES.md "$out/share/licenses/forgecue-cli/THIRD_PARTY_NOTICES.md"
              '';

            meta = commonMeta // {
              description = "Standalone multi-source developer notification CLI built on ForgeCue Core";
              mainProgram = "forgecue";
            };
          };

          forgecue-cabi = pkgs.rustPlatform.buildRustPackage {
            pname = "forgecue-cabi";
            inherit version;
            src = workspaceSrc;

            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [
              "-p"
              "forgecue-cabi"
            ];
            cargoTestFlags = [
              "-p"
              "forgecue-cabi"
            ];

            nativeBuildInputs = [
              pkgs.cmake
              pkgs.pkg-config
            ];

            buildInputs = [
              pkgs.sqlite
            ];

            dontUseCmakeConfigure = true;
            preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
            preCheck = ''
              unset AWS_LC_SYS_USE_SYSTEM
              export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
              export HOME="$TMPDIR"
              export XDG_CONFIG_HOME="$TMPDIR/.config"
              export XDG_DATA_HOME="$TMPDIR/.local/share"
              export XDG_CACHE_HOME="$TMPDIR/.cache"
            '';

            postInstall = ''
              if [ ! -f "$out/lib/libforgecue_cabi.so" ]; then
                cabi_so="$(find target -maxdepth 3 -path '*/release/libforgecue_cabi.so' | head -n 1)"
                install -Dm755 "$cabi_so" "$out/lib/libforgecue_cabi.so"
              fi
              install -Dm644 crates/forgecue-cabi/include/forgecue_cabi.h \
                "$out/include/forgecue_cabi.h"
              install -Dm644 LICENSE "$out/share/licenses/forgecue-cabi/LICENSE"
              install -Dm644 THIRD_PARTY_NOTICES.md "$out/share/licenses/forgecue-cabi/THIRD_PARTY_NOTICES.md"
            '';

            meta = commonMeta // {
              description = "Panic-free C99 ABI shared library exposing ForgeCue Core";
            };
          };

          forgecue-gnome = pkgs.rustPlatform.buildRustPackage {
            pname = "forgecue-gnome";
            version = gnomeVersion;
            src = gnomeSrc;

            cargoRoot = "apps/linux-gnome";
            buildAndTestSubdir = "apps/linux-gnome";
            cargoLock.lockFile = ./apps/linux-gnome/Cargo.lock;

            dontUseCmakeConfigure = true;
            preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
            preCheck = ''
              unset AWS_LC_SYS_USE_SYSTEM
              export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
              export HOME="$TMPDIR"
              export XDG_CONFIG_HOME="$TMPDIR/.config"
              export XDG_DATA_HOME="$TMPDIR/.local/share"
              export XDG_CACHE_HOME="$TMPDIR/.cache"
            '';

            nativeBuildInputs = [
              pkgs.cmake
              pkgs.gettext
              pkgs.pkg-config
              pkgs.wrapGAppsHook4
              pkgs.desktop-file-utils
            ];

            buildInputs = [
              pkgs.sqlite
              pkgs.glib
              pkgs.gtk4
              pkgs.libadwaita
              pkgs.adwaita-icon-theme
              pkgs.gsettings-desktop-schemas
            ];

            postInstall = ''
              install -Dm644 apps/linux-gnome/data/io.forgecue.Gnome.desktop \
                "$out/share/applications/io.forgecue.Gnome.desktop"
              install -Dm644 apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml \
                "$out/share/metainfo/io.forgecue.Gnome.metainfo.xml"
              install -Dm644 apps/linux-gnome/data/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg \
                "$out/share/icons/hicolor/scalable/apps/io.forgecue.Gnome.svg"
              while IFS= read -r lang; do
                lang="''${lang%%#*}"
                lang="$(printf '%s' "$lang" | tr -d '[:space:]')"
                [ -z "$lang" ] && continue
                mkdir -p "$out/share/locale/$lang/LC_MESSAGES"
                msgfmt --check -o "$out/share/locale/$lang/LC_MESSAGES/forgecue-gnome.mo" \
                  "apps/linux-gnome/po/$lang.po"
              done < apps/linux-gnome/po/LINGUAS
              install -Dm644 LICENSE "$out/share/licenses/forgecue-gnome/LICENSE"
              install -Dm644 THIRD_PARTY_NOTICES.md "$out/share/licenses/forgecue-gnome/THIRD_PARTY_NOTICES.md"
            '';

            meta = commonMeta // {
              description = "Native GNOME (GTK 4 + Libadwaita) developer notification inbox";
              mainProgram = "forgecue-gnome";
            };
          };

          forgecue-kde = stdenv.mkDerivation {
            pname = "forgecue-kde";
            inherit version;
            src = kdeSrc;

            nativeBuildInputs = [
              pkgs.cmake
              pkgs.gettext
              pkgs.ninja
              pkgs.kdePackages.extra-cmake-modules
              pkgs.kdePackages.wrapQtAppsHook
              pkgs.pkg-config
              pkgs.desktop-file-utils
            ];

            buildInputs = [
              forgecue-cabi
              pkgs.kdePackages.qtbase
              pkgs.kdePackages.qtdeclarative
              pkgs.kdePackages.qtsvg
              pkgs.kdePackages.qtwayland
              pkgs.kdePackages.kirigami
              pkgs.kdePackages.kirigami-addons
              pkgs.kdePackages.kstatusnotifieritem
              pkgs.kdePackages.knotifications
              pkgs.kdePackages.kwindowsystem
              pkgs.kdePackages.kiconthemes
              pkgs.kdePackages.kcolorscheme
              pkgs.kdePackages.ki18n
              pkgs.kdePackages.kcoreaddons
              pkgs.kdePackages.kconfig
              pkgs.kdePackages.qqc2-desktop-style
              pkgs.kdePackages.breeze
              pkgs.kdePackages.breeze-icons
            ];

            cmakeFlags = [
              "-DFORGECUE_ENABLE_VELOPACK=OFF"
              "-DFORGECUE_CABI_LIB_DIR=${forgecue-cabi}/lib"
              "-DFORGECUE_CABI_INCLUDE_DIR=${forgecue-cabi}/include"
              "-DCMAKE_INSTALL_LIBDIR=lib"
              "-DBUILD_TESTING=OFF"
            ];

            postInstall = ''
              install -Dm644 ${./LICENSE} "$out/share/licenses/forgecue-kde/LICENSE"
              install -Dm644 ${./THIRD_PARTY_NOTICES.md} "$out/share/licenses/forgecue-kde/THIRD_PARTY_NOTICES.md"
            '';

            meta = commonMeta // {
              description = "Native KDE Plasma 6 (Qt 6 + Kirigami 6) developer notification hub";
              mainProgram = "forgecue-kde";
            };
          };
        in
        {
          inherit
            forgecue-cli
            forgecue-cabi
            forgecue-gnome
            forgecue-kde
            ;
          default = forgecue-cli;
        };
    in
    {
      overlays.default = final: _prev: builtins.removeAttrs (mkPackages final) [ "default" ];

      packages = forAllSystems (system: mkPackages nixpkgs.legacyPackages.${system});

      apps = forAllSystems (
        system:
        let
          pkgsOut = self.packages.${system};
        in
        {
          default = {
            type = "app";
            program = nixpkgs.lib.getExe pkgsOut.forgecue-cli;
          };
          forgecue-cli = {
            type = "app";
            program = nixpkgs.lib.getExe pkgsOut.forgecue-cli;
          };
          forgecue-gnome = {
            type = "app";
            program = nixpkgs.lib.getExe pkgsOut.forgecue-gnome;
          };
          forgecue-kde = {
            type = "app";
            program = nixpkgs.lib.getExe pkgsOut.forgecue-kde;
          };
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          rustTools = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            pkgs.rust-analyzer
            pkgs.cmake
            pkgs.pkg-config
            pkgs.just
          ];
        in
        {
          default = pkgs.mkShell {
            packages = rustTools;
          };

          gnome = pkgs.mkShell {
            packages = rustTools ++ [
              pkgs.gettext
              pkgs.desktop-file-utils
              pkgs.appstream
              pkgs.glib
              pkgs.gtk4
              pkgs.libadwaita
              pkgs.adwaita-icon-theme
              pkgs.gsettings-desktop-schemas
            ];
          };

          kde = pkgs.mkShell {
            packages = rustTools ++ [
              pkgs.gettext
              pkgs.ninja
              pkgs.patchelf
              pkgs.desktop-file-utils
              pkgs.appstream
              pkgs.kdePackages.extra-cmake-modules
              pkgs.kdePackages.qtbase
              pkgs.kdePackages.qtdeclarative
              pkgs.kdePackages.qtsvg
              pkgs.kdePackages.qtwayland
              pkgs.kdePackages.kirigami
              pkgs.kdePackages.kirigami-addons
              pkgs.kdePackages.kstatusnotifieritem
              pkgs.kdePackages.knotifications
              pkgs.kdePackages.kwindowsystem
              pkgs.kdePackages.kiconthemes
              pkgs.kdePackages.kcolorscheme
              pkgs.kdePackages.ki18n
              pkgs.kdePackages.kcoreaddons
              pkgs.kdePackages.kconfig
              pkgs.kdePackages.qqc2-desktop-style
              pkgs.kdePackages.breeze
              pkgs.kdePackages.breeze-icons
            ];
          };
        }
      );

      checks = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          pkgsOut = self.packages.${system};
        in
        {
          inherit (pkgsOut)
            forgecue-cli
            forgecue-cabi
            forgecue-gnome
            forgecue-kde
            ;

          metadata-validation = pkgs.runCommand "forgecue-metadata-validation"
            {
              nativeBuildInputs = [
                pkgs.desktop-file-utils
                pkgs.appstream
              ];
            }
            ''
              desktop-file-validate ${./apps/linux-gnome/data/io.forgecue.Gnome.desktop}
              appstreamcli validate --no-net ${./apps/linux-gnome/data/io.forgecue.Gnome.metainfo.xml}
              desktop-file-validate ${./apps/linux-kde/data/org.forgecue.kde.desktop}
              appstreamcli validate --no-net ${./apps/linux-kde/data/org.forgecue.kde.metainfo.xml}
              touch "$out"
            '';
        }
      );
    };
}
