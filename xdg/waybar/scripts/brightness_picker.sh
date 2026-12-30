#!/usr/bin/env bash

device="${1:-intel_backlight}"
current=$(brightnessctl --device="$device" get)
max=$(brightnessctl --device="$device" max)
percent=$((current * 100 / max))

level=$(seq 0 100 | vicinae dmenu --placeholder 'Brightness (%): ' --query "$percent") || exit 0

case "$level" in
  ''|*[!0-9]*) exit 0 ;;
esac

if [ "$level" -le 100 ]; then
  brightnessctl --device="$device" set "${level}%"
fi
