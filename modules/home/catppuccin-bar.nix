{ config, inputs, lib, pkgs, ... }:
let
  ags = inputs.ags.packages.${pkgs.stdenv.hostPlatform.system};
  cfg = config.dotfiles.niri;
  runtime = ags.ags.override {
    extraPackages = with ags; [ battery bluetooth brightness network wireplumber ];
  };
  entrypoint = "${config.xdg.configHome}/ags/catppuccin-bar/app.ts";
in
{
  options.dotfiles.niri.agsFlavor = lib.mkOption {
    type = lib.types.enum [ "latte" "frappe" "macchiato" "mocha" ];
    default = "mocha";
    description = "Catppuccin flavor for the AGS bar.";
  };

  config = {
    dotfiles.niri.enableWaybar = false;
    home.packages = [ runtime pkgs.adwaita-icon-theme ];
    xdg.configFile."ags/catppuccin-bar".source = config.lib.file.mkOutOfStoreSymlink
      "${config.home.homeDirectory}/Dotfiles/xdg/ags/catppuccin-bar";

    systemd.user.services.catppuccin-bar = {
      Unit = {
        Description = "Catppuccin AGS bar for Niri";
        PartOf = [ "graphical-session.target" ];
        After = [ "graphical-session.target" ];
        Requisite = [ "graphical-session.target" ];
        Conflicts = [ "waybar.service" ];
      };
      Service = {
        ExecStart = ''${lib.getExe runtime} run --gtk 4 "${entrypoint}"'';
        Environment = [
          "AGS_FLAVOR=${cfg.agsFlavor}"
          "AGS_BACKLIGHT_DEVICE=${if cfg.hasBacklight then cfg.backlightDevice else ""}"
        ];
        Restart = "on-failure";
        RestartSec = 2;
      };
      Install.WantedBy = [ "niri.service" ];
    };
  };
}
