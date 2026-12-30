- Check which computer you are currently operating on by opening the current-computer file. Assume questions always are related to the current machine.
- never run `just` commands or `nix switch` commands without approval first
- validate both generated Niri host configurations with `niri validate -c <generated-config>` after Niri configuration changes
- when I refer to pi, I am talking about pi agent, not raspberry pi
- do NOT update the README unless asked. Suggest it could be updated when it's relevant and I will decide.

## Configuration ownership

- `hosts/` selects a machine's modules and contains its identity, hardware, and
  personal overrides. A new host opts in to capabilities explicitly.
- `modules/nixos/` and `modules/darwin/` own system services, login sessions,
  hardware integration, and system defaults. Put packages in
  `environment.systemPackages` only if the system (or every user) needs them.
- `modules/home/common.nix` owns my cross-platform user tools and shell;
  `modules/home/linux.nix` and `darwin.nix` own OS-wide user settings.
  `modules/home/niri.nix` is an opt-in graphical desktop capability shared by
  NixOS and Ubuntu. Personal CLI tools and applications go in `home.packages`.
- `modules/home/ubuntu.nix` holds workarounds for standalone Home Manager on
  Ubuntu. Ubuntu installs Niri and its login session; Home Manager configures
  my Niri user environment. On NixOS, `modules/nixos/niri-session.nix` owns
  Niri's system integration instead.
- `modules/darwin/brew.nix` owns common Homebrew casks; a macOS host can add
  casks directly via `homebrew.casks`. Use casks for applications installed via
  Homebrew, not for tools already managed by Home Manager.

The Niri module generates `~/.config/niri/config.kdl` with includes of
`xdg/niri/common.kdl` and the host KDL selected in `hosts/`. Niri needs version
25.11 or newer for includes (check the Ubuntu-installed version). Put shared
bindings and layout in `common.kdl`, outputs and hardware workarounds in the
host KDL. Waybar themes live in `xdg/waybar/themes/`; the Home Manager Niri
module hides the classic theme's backlight control on the desktop. Select
`mac` or `classic` with `dotfiles.niri.waybarTheme` in the host's Home Manager
configuration and apply the host configuration to change themes.
Keep the checkout at `~/Dotfiles` on Linux: several user scripts and live
symlinks rely on that path.

Build before switching: `nixos-rebuild build --flake .#BenjaminDesktop-NixOS`
on NixOS, `home-manager build --flake .#benjamin@linux-cdds-laptop` on Ubuntu,
or `darwin-rebuild build --flake .#<host>` on macOS. Validate each generated
Niri config with `niri validate -c <path-to-generated-config>`.
