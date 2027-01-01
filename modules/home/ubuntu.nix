{ pkgs, ... }:
{
  # Ubuntu's desktop environment also needs to see Nix-installed applications.
  home.sessionVariables.XDG_DATA_DIRS = "$HOME/.nix-profile/share:/var/lib/snapd/desktop:/usr/local/share:/usr/share:/nix/var/nix/profiles/default/share";
  # Nix's Qt cannot initialize OpenGL with this Ubuntu host's graphics drivers.
  # Vicinae's Qt Quick window works without that integration using software rendering.
  systemd.user.services.vicinae.Service.Environment = [ "QT_QUICK_BACKEND=software" ];

  # The native build uses Ubuntu's PAM helpers and graphics drivers.
  programs.hyprlock.package = pkgs.writeShellScriptBin "hyprlock" ''
    exec /usr/bin/hyprlock "$@"
  '';
  home.packages = [
    pkgs._1password-gui
    (pkgs.writeShellApplication {
      name = "fix_headphones.sh";
      runtimeInputs = [
        pkgs.wireplumber
        pkgs.pipewire
        pkgs.python3
        pkgs.gawk
        pkgs.coreutils
      ];
      text = builtins.readFile ../../scripts/fix_headphones.sh;
    })
    (pkgs.writeShellScriptBin "laptop-time-report" ''
      exec ${pkgs.python3}/bin/python "$HOME/Dotfiles/scripts/laptop-time-report" "$@"
    '')
  ];
}
