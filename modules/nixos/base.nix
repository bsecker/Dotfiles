{ config, inputs, lib, pkgs, ... }:
{
  nix.settings.experimental-features = [ "nix-command" "flakes" ];
  nixpkgs.config.allowUnfree = true;

  time.timeZone = "Europe/Zurich";
  i18n.defaultLocale = "en_GB.UTF-8";
  services.xserver.xkb.layout = "us";

  programs.zsh.enable = true;
  users.defaultUserShell = pkgs.zsh;
  services.tailscale.enable = true;

  # Share the desktop apps on hosts that opt into the Niri session.
  services.gvfs.enable = lib.mkIf config.programs.niri.enable true; # Luciole network stores
  home-manager.sharedModules = lib.mkIf config.programs.niri.enable [
    ({ pkgs, pkgs-unstable, ... }:
      let
        system = pkgs.stdenv.hostPlatform.system;
      in
      {
        home.packages = with pkgs; [
          inputs.luciole.packages.${system}.default
          inputs.zen-browser.packages.${system}.default
          godot
          pkgs-unstable.obsidian
          qview
          krita
          unzip
          qbittorrent
          vlc
          prismlauncher
        ]
        ++ lib.optional (!config.programs.firefox.enable) firefox-bin
        ++ builtins.filter (lib.meta.availableOn pkgs.stdenv.hostPlatform) [ discord spotify ];

        xdg.configFile."luciole/colors.toml".source = ../../xdg/luciole/colors.toml;

        xdg.desktopEntries."dev.noctalia.luciole" = {
          name = "Files";
          genericName = "File Manager";
          comment = "Browse and manage files with Luciole";
          exec = "luciole %F";
          icon = "dev.noctalia.luciole";
          terminal = false;
          categories = [ "System" "FileTools" "FileManager" ];
          mimeType = [
            "inode/directory"
            "application/zip"
            "application/x-tar"
            "application/x-7z-compressed"
            "application/vnd.rar"
            "application/x-rar"
            "application/x-rar-compressed"
            "application/x-compressed-tar"
            "application/x-bzip2-compressed-tar"
            "application/x-bzip-compressed-tar"
            "application/x-xz-compressed-tar"
            "application/x-zstd-compressed-tar"
            "application/gzip"
            "application/x-bzip2"
            "application/x-xz"
            "application/zstd"
          ];
          startupNotify = true;
          settings = {
            Keywords = "Luciole;Files;";
            StartupWMClass = "dev.noctalia.luciole";
          };
        };
      })
  ];
}
