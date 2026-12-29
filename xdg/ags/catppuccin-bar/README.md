# Catppuccin AGS bar

A GTK 4 / AGS 3 bar for Niri, modeled on the [Catppuccin Waybar preview](https://github.com/catppuccin/waybar). It prefers `eDP-1` and falls back to the first output. The official Waybar palettes are in `palettes/` under the included MIT license (upstream revision `ee8ed32b4f63e9c417249c109818dcc05a2e25da`).

- **Left:** clickable workspace dots; teal marks the active workspace, red marks urgency.
- **Right, from the edge inward:** clock, date, battery, brightness, sound, network, Bluetooth.
- Click the date for a calendar. Click brightness for a slider or scroll to adjust. Click sound to mute, scroll to change volume, or right-click to open Pavucontrol. Network opens `nmtui`; Bluetooth opens Blueman.

Niri workspaces use the compositor's event stream. Astal supplies live battery (UPower), brightness, sound (WirePlumber), network (NetworkManager), and Bluetooth (BlueZ) updates. Battery and brightness are hidden if the hardware is absent.

## Home Manager

`modules/home/catppuccin-bar.nix` is enabled only on `benjamin-mac-nixos` and replaces its Waybar user service. Set `dotfiles.niri.agsFlavor` to `latte`, `frappe`, `macchiato`, or `mocha` (default). Once the configuration is applied, restart `catppuccin-bar.service` to pick up edits to the app or CSS; the config is linked to `~/Dotfiles`.

## Preview without applying the host configuration

From the repo root in Niri, build the configured AGS runtime with the required Astal libraries:

```sh
profile=$(nix build --no-link --print-out-paths \
  .#nixosConfigurations.benjamin-mac-nixos.config.home-manager.users.benjamin.home.path)
AGS_FLAVOR=mocha AGS_BACKLIGHT_DEVICE=apple-panel-bl \
  "$profile/bin/ags" run --gtk 4 ./xdg/ags/catppuccin-bar/app.ts
```

If Waybar is running, both bars will reserve room until the preview exits. Quit with `Ctrl+C` or `ags quit -i catppuccin-bar`.
