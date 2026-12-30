#!/usr/bin/env bash

choice=$(printf '%s\n' 'Lock' 'Logout' 'Suspend' 'Reboot' 'Shutdown' | vicinae dmenu --placeholder 'Power: ') || exit 0

case "$choice" in
  Lock) systemctl --user start hyprlock.service ;;
  Logout) niri msg action quit ;;
  Suspend) systemctl suspend ;;
  Reboot) systemctl reboot ;;
  Shutdown) systemctl poweroff ;;
esac
