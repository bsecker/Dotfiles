{ config, inputs, lib, pkgs, ... }:
let
  # wallPaper = "Dotfiles/wallpapers/city-japan-artwork.jpg";
  # wallPaper = "Dotfiles/wallpapers/cloudy-landscape.jpg";
  wallPaper = "Dotfiles/wallpapers/pinkish-gradient.png";
  cfg = config.dotfiles.niri;
  dotfiles = "${config.home.homeDirectory}/Dotfiles";
  link = path: config.lib.file.mkOutOfStoreSymlink "${dotfiles}/${path}";
  # Keep store IDs so shortcuts and extension data work across install methods.
  vicinaeStoreExtension = name: pkgs.symlinkJoin {
    name = "store.vicinae.${name}";
    paths = [ inputs.vicinae-extensions.packages.${pkgs.stdenv.hostPlatform.system}.${name} ];
  };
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
  lockScreen = "${pkgs.systemd}/bin/systemctl --user start hyprlock.service";
  waybarDir = "${config.xdg.configHome}/waybar";
  waybarThemeDir = "${waybarDir}/themes/${cfg.waybarTheme}";
  withWaybarBacklight = theme: theme // lib.optionalAttrs (theme ? backlight) {
    backlight = theme.backlight // {
      device = cfg.backlightDevice;
      "on-click" = "$HOME/Dotfiles/xdg/waybar/scripts/brightness_picker.sh ${lib.escapeShellArg cfg.backlightDevice}";
      "on-scroll-up" = "brightnessctl --device=${lib.escapeShellArg cfg.backlightDevice} set +5%";
      "on-scroll-down" = "brightnessctl --device=${lib.escapeShellArg cfg.backlightDevice} set 5%-";
    };
  };
  waybarModules = builtins.filter (name: cfg.hasBacklight || name != "backlight");
  classicWaybar = builtins.head (builtins.fromJSON (builtins.readFile ../../xdg/waybar/themes/classic/config.json));
  classicWaybarConfig = withWaybarBacklight (classicWaybar // {
    "group/system" = classicWaybar."group/system" // {
      modules = waybarModules classicWaybar."group/system".modules;
    };
  });
  macWaybar = builtins.fromJSON (builtins.readFile ../../xdg/waybar/themes/mac/mac-config-waybar);
  macWaybarConfig = withWaybarBacklight (macWaybar // {
    "modules-right" = waybarModules macWaybar."modules-right";
  });
in
{
  imports = [ ./catppuccin-bar.nix ];

  options.dotfiles.niri = {
    hostConfig = lib.mkOption {
      type = lib.types.path;
      description = "Host-specific Niri KDL included after the shared configuration.";
    };
    enableWaybar = lib.mkEnableOption "the Waybar status bar" // { default = true; };
    waybarTheme = lib.mkOption {
      type = lib.types.enum [ "classic" "mac" ];
      default = "classic";
      description = "Waybar theme for this host.";
    };
    hasBacklight = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether to show the laptop backlight control in the status bar.";
    };
    backlightDevice = lib.mkOption {
      type = lib.types.str;
      default = "intel_backlight";
      description = "Backlight device used by the status bar.";
    };
  };

  config = {
    home.packages = with pkgs; [
      kitty
      pavucontrol
      playerctl
      mako
      nerd-fonts.jetbrains-mono
      brightnessctl
      wlsunset
      wl-clipboard
      pomodoro
      xwayland-satellite
    ] ++ lib.optional cfg.enableWaybar pkgs.waybar;

    systemd.user.services.swaybg = mkNiriService "${pkgs.swaybg}/bin/swaybg -m fill -i %h/${wallPaper}";
    # Waybar does not auto-discover the generated file named "config".
    systemd.user.services.waybar = lib.mkIf cfg.enableWaybar (mkNiriService ''${pkgs.waybar}/bin/waybar --config "${waybarThemeDir}/config.json" --style "${waybarThemeDir}/style.css"'');
    systemd.user.services.mako = mkNiriService "${pkgs.mako}/bin/mako";
    systemd.user.services.wlsunset = mkNiriService "${pkgs.wlsunset}/bin/wlsunset -t 3500 -s 19:00 -S 06:30";
    # Hyprlock stays in the foreground. A shared unit lets swayidle return
    # without waiting for an unlock and prevents duplicate lock processes.
    systemd.user.services.hyprlock = {
      Unit = {
        Description = "Lock the Niri session";
        PartOf = [ "graphical-session.target" ];
        AssertPathExists = "/etc/pam.d/hyprlock";
      };
      Service = {
        Type = "exec";
        # Capture the desktop before the lock surfaces are shown.
        ExecStart = lib.getExe config.programs.hyprlock.package;
      };
    };
    systemd.user.services.swayidle = mkNiriService "${pkgs.swayidle}/bin/swayidle -w timeout 600 '${lockScreen}' timeout 601 'niri msg action power-off-monitors' before-sleep '${lockScreen}' lock '${lockScreen}'";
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

    xdg.configFile."kitty/kitty.conf".source = ../../xdg/kitty/kitty.conf;
    xdg.configFile."kitty/catppuccin-mocha.conf".source = ../../xdg/kitty/catppuccin-mocha.conf;
    xdg.configFile."niri/config.kdl".text = ''
      include "${../../xdg/niri/common.kdl}"
      include "${cfg.hostConfig}"
    '';
    xdg.configFile."waybar/themes/classic/config.json" = lib.mkIf cfg.enableWaybar {
      text = builtins.toJSON [ classicWaybarConfig ];
    };
    xdg.configFile."waybar/themes/classic/style.css" = lib.mkIf cfg.enableWaybar {
      source = ../../xdg/waybar/themes/classic/style.css;
    };
    xdg.configFile."waybar/themes/mac/config.json" = lib.mkIf cfg.enableWaybar {
      text = builtins.toJSON macWaybarConfig;
    };
    xdg.configFile."waybar/themes/mac/style.css" = lib.mkIf cfg.enableWaybar {
      source = ../../xdg/waybar/themes/mac/style.css;
    };
    xdg.configFile."waybar/scripts" = lib.mkIf cfg.enableWaybar {
      source = link "xdg/waybar/scripts";
    };
    xdg.configFile."mako".source = ../../xdg/mako;
    programs.vicinae = {
      enable = true;
      package = inputs.vicinae.packages.${pkgs.stdenv.hostPlatform.system}.default;
      mutableSettings = false;
      systemd.enable = true;
      extensions = map vicinaeStoreExtension [
        "kde-connect"
        "nix"
      ];
      settings = {
        "$schema" = "https://vicinae.com/schemas/config.json";
        theme.dark.name = "catppuccin-macchiato";
        launcher_window = {
          dim_background = true;
          layer_shell.enabled = true;
        };
        providers.ai.preferences = {
          providers.opencode = {
            type = "opencode";
            fields = {};
          };
          defaultModel = "opencode:openai/gpt-6-luna";
          instructions = "";
          enableTools = true;
        };
        telemetry.system_info = false;
      };
    };
    programs.hyprlock = {
      enable = true;
      extraConfig = builtins.replaceStrings
        [ "$HOME/.config/hypr/mocha.conf" "$HOME/.config/background" "blur_passes = 0" ]
        [ "${config.xdg.configHome}/hypr/mocha.conf" "screenshot" "blur_passes = 4\n  blur_size = 8" ]
        (builtins.readFile ../../xdg/hyprlock/hyprlock.conf);
    };
    xdg.configFile."hypr/mocha.conf".source = ../../xdg/hyprlock/mocha.conf;
    xdg.dataFile."applications/chromium_daemon.desktop".source = ../../xdg/applications/chromium_daemon.desktop;
  };
}
