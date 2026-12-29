{ lib, pkgs, ... }:
let
  username = "benjamin";
  homeDir = "/home/${username}";
in
{
  imports = [
    ../modules/nixos/aurora.nix
    ../modules/nixos/niri-session.nix
  ];

  # Aurora installer profile and filesystem identities. Preserve these values
  # across rebuilds; they describe the existing installation.
  aurora.desktop = "minimal";
  system.stateVersion = "26.05";
  aurora.imageLayout = lib.mkForce {
    rootUUID = "3e38403c-c023-5cd8-ad8a-2b5201ea9a1e";
    bootUUID = "8fa8c04c-7c24-55db-bbf5-5b077e43a6a5";
    efiUUID = "1F0F-7CA6";
    perInstallDevices = true;
  };

  networking.hostName = "benjamin-mac-nixos";
  time.timeZone = "Europe/Zurich";
  i18n.defaultLocale = "en_GB.UTF-8";
  services.xserver.xkb.layout = "us";

  aurora.firstboot.passwordHooks = false;
  aurora.openssh.startAtBoot = true;
  aurora.update.flake = "${homeDir}/Dotfiles#benjamin-mac-nixos";

  users.users.${username} = {
    isNormalUser = true;
    extraGroups = [ "networkmanager" "wheel" ];
    hashedPasswordFile = "/var/lib/aurora/owner-password.hash";
  };
  services.openssh.enable = true;
  services.blueman.enable = true;
  services.power-profiles-daemon.enable = true;
  services.gnome.gnome-keyring.enable = true;
  security.pam.services.swaylock = { };
  nixpkgs.config.allowUnfree = true;

  # Keep Aurora's browser preferences and graphics integration.
  programs.firefox.enable = true;

  home-manager.extraSpecialArgs = {
    inherit username homeDir;
    gitEmail = "benjamin.secker@gmail.com";
    extraShellAliases = { };
  };
  home-manager.users.${username} = {
    imports = [ ../modules/home/linux.nix ../modules/home/niri.nix ];
    dotfiles.niri.hostConfig = ../xdg/niri/nixos-mac.kdl;
    dotfiles.niri.hasBacklight = true;
    dotfiles.niri.backlightDevice = "apple-panel-bl";
    home.packages = [ pkgs.playerctl ];
  };
}
