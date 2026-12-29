{ config, inputs, lib, pkgs, ... }:
{
  imports = [
    inputs.aurora.inputs.apple-silicon.nixosModules.default
    inputs.aurora.nixosModules.default
    inputs.aurora.nixosModules.image
    inputs.aurora.nixosModules.installed
  ];

  nixpkgs.overlays = [
    inputs.aurora.inputs.apple-silicon.overlays.default
    inputs.aurora.overlays.default
  ];
  nix.registry.nixpkgs.flake =
    lib.mkDefault inputs.aurora.inputs.nixpkgs;

  # Niri does not reserve space for the camera notch. Match Aurora's Plasma
  # default, while respecting an explicit `aurora-control notch on` preference.
  # Keep this before GDM/Niri starts so the compositor sees the usable mode.
  systemd.services.display-manager = lib.mkIf
    (config.programs.niri.enable && config.services.displayManager.gdm.enable) {
      serviceConfig.ExecStartPre = lib.mkAfter [
        "-+${pkgs.writeShellScript "aurora-niri-notch" ''
          if [ "$(cat /var/lib/aurora/control/notch 2>/dev/null)" = shown ]; then exit 0; fi
          for f in /sys/class/drm/card*-eDP-*/notch; do
            if [ "$(cat "$f" 2>/dev/null)" = shown ]; then echo hidden > "$f"; fi
          done
        ''}"
      ];
    };
}
