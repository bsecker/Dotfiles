{ config, lib, pkgs, ... }:
{
  programs.niri.enable = true;
  services.displayManager.gdm.enable = true;
  services.displayManager.defaultSession = "niri";
  systemd.services.display-manager.path = [ pkgs.niri ];

  # Keep PAM password-only; Hyprlock can talk to fprintd directly.
  security.pam.services.hyprlock.fprintAuth = false;
  services.blueman.enable = lib.mkDefault config.hardware.bluetooth.enable;

  xdg.portal = {
    enable = true;
    extraPortals = [ pkgs.xdg-desktop-portal-gtk ];
  };

  services.pipewire = {
    enable = true;
    alsa.enable = true;
    alsa.support32Bit = lib.mkDefault pkgs.stdenv.hostPlatform.isx86_64;
    pulse.enable = true;
  };
  security.rtkit.enable = true;
}
