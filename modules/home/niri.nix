{ config, lib, pkgs, ... }:
let
  wallPaper = "Dotfiles/wallpapers/1.jpg";
  cfg = config.dotfiles.niri;
  dotfiles = "${config.home.homeDirectory}/Dotfiles";
  link = path: config.lib.file.mkOutOfStoreSymlink "${dotfiles}/${path}";
  pomodoro = pkgs.writeShellScriptBin "pomodoro" ''
    exec ${pkgs.python3.withPackages (pythonPackages: [ pythonPackages.evdev ])}/bin/python ${dotfiles}/xdg/pomodoro/pomodoro.py "$@"
  '';
  mkNiriService = command: {
    Unit = {
      PartOf = [ "graphical-session.target" ];
      After = [ "graphical-session.target" ];
      Requisite = [ "graphical-session.target" ];
    };
    Service = {
      ExecStart = command;
      Restart = "on-failure";
    };
    Install.WantedBy = [ "niri.service" ];
  };
  waybarDir = "${config.xdg.configHome}/waybar";
  waybarThemeDir = "${waybarDir}/themes/${cfg.waybarTheme}";
  waybarTemplate = builtins.fromJSON (builtins.readFile ../../xdg/waybar/themes/classic/config.json);
  waybarBase = if builtins.isList waybarTemplate then builtins.head waybarTemplate else waybarTemplate;
  waybarConfig = waybarBase // lib.optionalAttrs (waybarBase ? backlight) {
    backlight = waybarBase.backlight // {
      device = cfg.backlightDevice;
      "on-click" = "$HOME/Dotfiles/xdg/waybar/scripts/brightness_picker.sh ${lib.escapeShellArg cfg.backlightDevice}";
      "on-scroll-up" = "brightnessctl --device=${lib.escapeShellArg cfg.backlightDevice} set +5%";
      "on-scroll-down" = "brightnessctl --device=${lib.escapeShellArg cfg.backlightDevice} set 5%-";
    };
  } // lib.optionalAttrs (waybarBase ? "group/system") {
    "group/system" = waybarBase."group/system" // {
      modules = if cfg.hasBacklight then waybarBase."group/system".modules
        else builtins.filter (name: name != "backlight") waybarBase."group/system".modules;
    };
  };
in
{
  options.dotfiles.niri = {
    hostConfig = lib.mkOption {
      type = lib.types.path;
      description = "Host-specific Niri KDL included after the shared configuration.";
    };
    waybarTheme = lib.mkOption {
      type = lib.types.enum [ "classic" "mac" ];
      default = "classic";
      description = "Waybar theme for this host.";
    };
    hasBacklight = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether to show the laptop backlight control in Waybar.";
    };
    backlightDevice = lib.mkOption {
      type = lib.types.str;
      default = "intel_backlight";
      description = "Backlight device used by Waybar and its brightness picker.";
    };
    swaylockPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.swaylock;
      description = "The swaylock package used by the Niri session.";
    };
  };

  config = {
    home.packages = with pkgs; [
      kitty
      fuzzel
      waybar
      pavucontrol
      playerctl
      mako
      cfg.swaylockPackage
      brightnessctl
      wlsunset
      wl-clipboard
      pomodoro
      xwayland-satellite
    ];

    systemd.user.services.swaybg = mkNiriService "${pkgs.swaybg}/bin/swaybg -m fill -i %h/${wallPaper}";
    # Waybar does not auto-discover the generated file named "config".
    systemd.user.services.waybar = mkNiriService ''${pkgs.waybar}/bin/waybar --config "${waybarThemeDir}/config.json" --style "${waybarThemeDir}/style.css"'';
    systemd.user.services.mako = mkNiriService "${pkgs.mako}/bin/mako";
    systemd.user.services.wlsunset = mkNiriService "${pkgs.wlsunset}/bin/wlsunset -t 3500 -s 19:00 -S 06:30";
    systemd.user.services.swayidle = mkNiriService "${pkgs.swayidle}/bin/swayidle -w timeout 601 'niri msg action power-off-monitors' timeout 600 '${cfg.swaylockPackage}/bin/swaylock -f' before-sleep '${cfg.swaylockPackage}/bin/swaylock -f'";
    systemd.user.services.pomodoro = mkNiriService "${pomodoro}/bin/pomodoro daemon";
    systemd.user.services.openai-codex-usage = {
      Unit.Description = "Refresh OpenAI Codex usage cache";
      Service = {
        Type = "oneshot";
        ExecStart = "${pkgs.nodejs}/bin/node ${dotfiles}/scripts/openai-codex-usage-refresh.mjs";
      };
    };
    systemd.user.timers.openai-codex-usage = {
      Unit.Description = "Refresh OpenAI Codex usage cache every five minutes";
      Timer = {
        OnBootSec = "1m";
        OnUnitActiveSec = "5m";
        Persistent = true;
      };
      Install.WantedBy = [ "timers.target" ];
    };

    xdg.configFile."kitty/kitty.conf".text = ''
      include current-theme.conf
      allow_remote_control socket-only
      listen_on unix:''${XDG_RUNTIME_DIR}/kitty-{kitty_pid}
    '';
    xdg.configFile."niri/config.kdl".text = ''
      include "${../../xdg/niri/common.kdl}"
      include "${cfg.hostConfig}"
    '';
    xdg.configFile."waybar/themes/classic/config.json".text = builtins.toJSON [ waybarConfig ];
    xdg.configFile."waybar/themes/classic/style.css".source = ../../xdg/waybar/themes/classic/style.css;
    xdg.configFile."waybar/themes/mac/config.json".source = ../../xdg/waybar/themes/mac/mac-config-waybar;
    xdg.configFile."waybar/themes/mac/style.css".source = ../../xdg/waybar/themes/mac/style.css;
    xdg.configFile."waybar/scripts".source = link "xdg/waybar/scripts";
    xdg.configFile."mako".source = ../../xdg/mako;
    xdg.configFile."fuzzel/fuzzel.ini".source = ../../xdg/fuzzel/fuzzel.ini;
    xdg.configFile."swaylock".source = ../../xdg/swaylock;
    xdg.dataFile."applications/chromium_daemon.desktop".source = ../../xdg/applications/chromium_daemon.desktop;
  };
}
