{ config, inputs, lib, modulesPath, pkgs, pkgs-unstable, zen-browser, ... }:
let
  username = "benjamin";
  homeDir = "/home/${username}";
in
{
  # Host modules
  imports = [
    inputs.luciole.nixosModules.default
    (modulesPath + "/installer/scan/not-detected.nix")
    ../modules/nixos/niri-session.nix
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
  services.blueman.enable = true;

  # Prevent the Microsoft mouse receiver from waking the desktop.
  services.udev.extraRules = ''
    ACTION=="add|change", SUBSYSTEM=="usb", ATTR{idVendor}=="045e", ATTR{idProduct}=="07fd", TEST=="power/wakeup", ATTR{power/wakeup}="disabled"
  '';

  # Host identity, networking, and locale
  networking.hostName = "BenjaminDesktop-NixOS";
  networking.networkmanager.enable = true;
  time.timeZone = "Europe/Zurich";
  i18n.defaultLocale = "en_GB.UTF-8";
  services.xserver.xkb = {
    layout = "us";
    variant = "";
  };

  # User account
  users.users.${username} = {
    isNormalUser = true;
    description = "Benjamin";
    extraGroups = [ "networkmanager" "wheel" ];
  };


  programs.steam.enable = true;
  services.tailscale.enable = true;
  services.zerotierone.enable = true;
  programs.luciole.enable = true;
  services.gvfs.enable = true; # needed for luciole to use network stores

  services.ollama = {
    enable = true;
    package = pkgs.ollama-cuda;
  };


  # NixOS system settings
  programs.nix-ld.enable = true;
  nixpkgs.config.allowUnfree = true;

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

  # Home Manager: desktop-specific user configuration
  home-manager.extraSpecialArgs = {
    inherit username homeDir;
    gitEmail = "benjamin.secker@gmail.com";
    extraShellAliases = { };
  };
  home-manager.users.${username} = {
    imports = [ ../modules/home/linux.nix ../modules/home/niri.nix ];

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

    # Desktop applications
    home.packages = with pkgs; [
      firefox-bin
      zen-browser.packages.${pkgs.stdenv.hostPlatform.system}.default
      discord
      godot
      pkgs-unstable.obsidian
      feh
      krita
      unzip
      qbittorrent
      vlc
      spotify
      prismlauncher
    ];

    # Niri host-specific settings
    dotfiles.niri.hostConfig = ../xdg/niri/nixos-desktop.kdl;
    dotfiles.niri.hasBacklight = false;
  };
}
