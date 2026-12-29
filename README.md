# Dotfiles

My repo for tracking some of my customisation to my laptops/desktops.


## TODOs

- [x] update zsh history (home-manager config)
- [x] fzf reverse search seems broken on home laptop?

linux

- [x] fix nerd fonts not applying
- [x] install i3 or equivalent


NixOS

- [x] tailscale
- [x] fix steam
- [ ] bluetooth cli/tui

## Remember

- `nmtui` to edit wifi in niri

## Things to look into

```
Status Bar: waybar, eww, or custom scripts
Notifications: mako, swaync, or dunst
App Launcher: rofi, wofi, fuzzel, or tofi
Screen Locking: hyprlock
Idle Management: swayidle, hypridle
System Tools: htop, btop, nm-applet, blueman, pavucontrol
Audio Control: pavucontrol, pamixer scripts
Brightness Control: brightnessctl with custom bindings
Clipboard Manager: clipman, cliphist, or wl-clipboard scripts
Wallpaper Management: swaybg, swww, hyprpaper, or wpaperd
Theming: manually configuring gtk, qt, various apps, bars, compositor gaps and colors
Power Management: custom scripts or additional daemons
Greeter: gdm, sddm, lightdm, greetd
```

## Setup (NixOS desktop)

The former Ubuntu desktop is now managed as a complete NixOS system with Home Manager.
Keep the checkout at `~/Dotfiles`, which is also the path used by the Linux Home Manager
symlinks.

```
git clone https://github.com/bsecker/dotfiles ~/Dotfiles
cd ~/Dotfiles

# Build first to verify the configuration without activating it
sudo nix --extra-experimental-features 'nix-command flakes' run nixpkgs/nixos-26.05#nixos-rebuild -- build --flake "$HOME/Dotfiles#BenjaminDesktop-NixOS"

# Activate after reviewing the build
sudo nix --extra-experimental-features 'nix-command flakes' run nixpkgs/nixos-26.05#nixos-rebuild -- switch --flake "$HOME/Dotfiles#BenjaminDesktop-NixOS"
```

The host-specific boot and filesystem settings are in `hosts/nixos-desktop.nix`.

## Setup (Apple Silicon NixOS / Aurora)

**slop warning**

The `benjamin-mac-nixos` host uses Aurora's Apple Silicon modules, overlays, and
its own pinned nixpkgs, independently of the desktop's nixpkgs. It retains the
installer's minimal profile for the hardware stack, with this repo's Niri
session, GDM login, and shared Linux Home Manager configuration layered on top.

On the Mac, keep the checkout at `~/Dotfiles` and build without activating:

```
cd ~/Dotfiles
nixos-rebuild build --flake .#benjamin-mac-nixos
```

Personal settings, the installer profile, and filesystem UUIDs are in
`hosts/nixos-mac.nix`; Aurora integration lives in `modules/nixos/aurora.nix`.
The user's password hash
remains on the machine at `/var/lib/aurora/owner-password.hash`, outside Git and
the Nix store. Keep that file and the original `/etc/nixos` configuration intact.

The imported Aurora dependency pins are preserved in the root `flake.lock`.
The host declares `aurora.update.flake` pointing at
`/home/benjamin/Dotfiles#benjamin-mac-nixos`, so after activation `aurora-update`
updates this checkout instead of the factory `/etc/nixos` flake. It updates and
switches in one command; for build-first review, update only the `aurora` input
with `nix flake update aurora`, then build and review before approving activation.

Aurora retains ownership of the kernel, Mesa, PipeWire/audio routing, speaker
protection, Touch ID, firmware, backlight services, and checked Stage 2 updates.
The Mac-specific Niri configuration is `xdg/niri/nixos-mac.kdl`; Waybar uses
`apple-panel-bl` rather than the Intel laptop's backlight. The camera notch is
hidden before GDM starts unless an explicit `aurora-control notch on` preference
has been saved. Display scaling defaults to 2; no panel mode is forced.
Hyprlock uses Aurora's fprintd service for Touch ID unlock, with password
unlock still available through PAM.

Builds and configuration validation do not prove hardware behavior. After an
approved activation, check GDM/Niri login, screen locking and unlock by Touch ID
and password,
sound/speaker protection, screen and keyboard brightness, Wi-Fi/Bluetooth,
external displays, and lid-close suspend/resume on the Mac.

## Zen Browser theme

The NixOS Zen Browser package and its [Catppuccin Mocha (Mauve) theme](https://github.com/catppuccin/zen-browser)
are managed by the [Zen Browser Home Manager module](https://github.com/0xc000022070/zen-browser-flake#home-manager-reference).
The manual Ubuntu install and macOS Homebrew cask are unchanged.

To keep using an existing NixOS browser profile, set `programs.zen-browser.profiles.default.path`
and `.name` in the host's Home Manager config before the first switch. Find
these values in Zen's `profiles.ini` (usually `~/.config/zen/profiles.ini`) or
`about:profiles`. Otherwise Home Manager selects a new profile named `default`;
it does not move or delete the old profile's data.

## Setup (Ubuntu Home Manager)

Home Manager manages Hyprlock's
[Catppuccin Mocha config](https://github.com/catppuccin/hyprlock/tree/ed42b541c0070d6deb3bf16de2d983aaccec9480)
and launches Ubuntu's native binary for PAM and graphics integration. Install
it first with `sudo apt install hyprlock` on Ubuntu releases that package it
(such as 26.04). The Ubuntu package provides `/etc/pam.d/hyprlock`; if a manual
native install does not provide this file, create it with `sudoedit` before
activation:

```pam
#%PAM-1.0
@include common-auth
```

The lock service refuses to start without this file. After activation, test
password unlock before relying on idle or suspend locking.

```
# base install
sudo apt install curl
# install determinate nix - better and faster than base nix
curl -fsSL https://install.determinate.systems/nix | sh -s -- install
# install flake
nix run home-manager/release-26.05 -- switch --flake github:bsecker/dotfiles#benjamin@linux-cdds-laptop -b backup

# ensure that we can use zsh as the default shell (blocked otherwise by chsh)
echo "$(which zsh)" | sudo tee -a /etc/shells
chsh -s $(which zsh)

# Install tailscale manually
curl -fsSL https://tailscale.com/install.sh | sh

# Install zen manually (couldn't get hardware acceleration working, didn't want to go down the NixGL route)
# see also https://alternativebit.fr/posts/nixos/nix-opengl-and-ubuntu-integration-nightmare/
curl -fsSL https://github.com/zen-browser/updates-server/raw/refs/heads/main/install.sh | $SHELL

# Install electron apps manually, because wrapping this with nix is painful
# Cursor
# Discord (tbh this does work with nix but is a bit laggy)
# Alacritty (needs building from source?)
# Signal

```

## Setup (macos)

roughly...

```
# install homebrew manually, first
sudo mkdir -p /etc/nix-darwin
sudo chown $(id -nu):$(id -ng) /etc/nix-darwin
cd /etc/nix-darwin
git clone https://github.com/bsecker/dotfiles
# move everything inside to /etc/nix-darwin

# took a few tries to get working, follow nix-darwin instructions on github first
sudo nix --extra-experimental-features 'nix-command flakes' run nix-darwin/nix-darwin-25.11#darwin-rebuild -- switch
   --flake .#Benjamin-Laptop-Home 2>&1
```
