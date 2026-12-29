# AGS Mac bar preview

A standalone AGS 3 / GTK 4 take on the Mac Waybar theme: two translucent pills,
a clear center for the camera notch, and the same top and side margins. It runs
on one output, preferring the MacBook’s `eDP-1`.

From the repository root, in a Niri session with AGS available:

```sh
# Temporarily replace Waybar; restore it when the preview exits.
(
  set -e
  systemctl --user stop waybar.service
  trap 'systemctl --user start waybar.service' EXIT
  ags run ./xdg/ags/mac-bar/app.ts
)
```

Press Ctrl+C in the preview terminal, or run `ags quit -i mac-bar` from another
terminal. You can also run just the `ags run` command to keep Waybar running,
but both bars will reserve space at the top.

The Apple button opens Fuzzel (right-click for power options). The focused app
ID and clickable workspace dots follow Niri events. The right pill has
Bluetooth, network, volume, audio settings, brightness, battery and a clickable
clock with a calendar. Scroll over volume or brightness to adjust it. Battery
and brightness are hidden when the device isn't present; set
`AGS_BACKLIGHT_DEVICE` to override the `apple-panel-bl` default. Some controls
reuse the existing Waybar helper scripts and desktop tools.

This prototype does not include a system tray or change the Waybar service,
Home Manager, or Niri configuration.
