{ pkgs, ... }:
{
  # Ubuntu's desktop environment also needs to see Nix-installed applications.
  home.sessionVariables.XDG_DATA_DIRS = "$HOME/.nix-profile/share:/var/lib/snapd/desktop:/usr/local/share:/usr/share:/nix/var/nix/profiles/default/share";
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
