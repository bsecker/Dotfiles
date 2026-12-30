{ config, lib, modulesPath, pkgs, ... }:
let
  username = "benjamin";
  homeDir = "/home/${username}";
in
{
  # Host modules
  imports = [
    (modulesPath + "/installer/scan/not-detected.nix")
    ../modules/nixos/niri-session.nix
    ../modules/nixos/vicinae.nix
    ../modules/nixos/heos-speakers.nix
  ];

  # Boot and hardware
  boot.loader.systemd-boot.enable = true;
  boot.loader.efi.canTouchEfiVariables = true;
  boot.loader.systemd-boot.configurationLimit = 5;
  boot.initrd.availableKernelModules = [ "xhci_pci" "ahci" "nvme" "usbhid" "usb_storage" "sd_mod" ];
  boot.initrd.kernelModules = [ ];
  boot.kernelModules = [ ];
  boot.extraModulePackages = [ ];

  # Filesystems
  fileSystems."/" = {
    device = "/dev/disk/by-uuid/03f56901-2904-46fd-82a0-806317458e10";
    fsType = "btrfs";
  };
  fileSystems."/home" = {
    device = "/dev/disk/by-uuid/03f56901-2904-46fd-82a0-806317458e10";
    fsType = "btrfs";
    options = [ "subvol=home" ];
  };
  fileSystems."/nix" = {
    device = "/dev/disk/by-uuid/03f56901-2904-46fd-82a0-806317458e10";
    fsType = "btrfs";
    options = [ "subvol=nix" ];
  };
  fileSystems."/boot" = {
    device = "/dev/disk/by-uuid/7BBA-669F";
    fsType = "vfat";
    options = [ "fmask=0077" "dmask=0077" ];
  };
  swapDevices = [ ];

  # Platform and graphics
  nixpkgs.hostPlatform = lib.mkDefault "x86_64-linux";
  hardware.cpu.intel.updateMicrocode = lib.mkDefault config.hardware.enableRedistributableFirmware;
  services.xserver.videoDrivers = [ "nvidia" ];
  hardware.graphics.enable = true;
  hardware.nvidia.open = true;
  hardware.nvidia.powerManagement.enable = true;
  hardware.nvidia.powerManagement.kernelSuspendNotifier = true;
  hardware.bluetooth.enable = true;

  # Prevent the Microsoft mouse receiver from waking the desktop.
  # TODO this doesn't actually work
  services.udev.extraRules = ''
    ACTION=="add|change", SUBSYSTEM=="usb", ATTR{idVendor}=="045e", ATTR{idProduct}=="07fd", TEST=="power/wakeup", ATTR{power/wakeup}="disabled"
  '';

  # Host identity and networking
  networking.hostName = "BenjaminDesktop-NixOS";
  networking.networkmanager.enable = true;
  services.xserver.xkb.variant = "";

  # User account
  users.users.${username} = {
    isNormalUser = true;
    description = "Benjamin";
    extraGroups = [ "networkmanager" "wheel" ];
  };


  programs.steam.enable = true;
  services.zerotierone.enable = true;

  services.ollama = {
    enable = true;
    package = pkgs.ollama-cuda;
  };


  # NixOS system settings
  programs.nix-ld.enable = true;

  # override btop to enable CUDA support
  nixpkgs.overlays = [
    (_final: prev: {
      btop = prev.btop.override { cudaSupport = true; };
    })
  ];
  services.openssh.enable = true;

#   systemd.sleep.settings.Sleep = {
#     HibernateDelaySec = "1h";
# };

  system.stateVersion = "26.05";

  home-manager.extraSpecialArgs = {
    inherit username homeDir;
    gitEmail = "benjamin.secker@gmail.com";
    extraShellAliases = { };
  };
  home-manager.users.${username} = {
    imports = [ ../modules/home/linux.nix ../modules/home/niri.nix ];
    dotfiles.niri.hostConfig = ../xdg/niri/nixos-desktop.kdl;
    dotfiles.niri.hasBacklight = false;
  };
}
