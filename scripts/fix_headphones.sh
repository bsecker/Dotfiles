#!/usr/bin/env bash
set -euo pipefail

for command in wpctl pw-cli pw-dump python3; do
    if ! command -v "$command" >/dev/null 2>&1; then
        echo "Missing required command: $command" >&2
        exit 1
    fi
done

find_jabra() {
    pw-dump | python3 -c '
import json
import sys

kind = sys.argv[1]
# Profile changes can make pw-dump emit additional JSON updates.
objects, _ = json.JSONDecoder().raw_decode(sys.stdin.read().lstrip())
for obj in objects:
    props = obj.get("info", {}).get("props", {})
    if kind == "device":
        matches = props.get("device.name") == "bluez_card.6C_FB_ED_E4_CE_61"
    else:
        matches = (
            props.get("media.class") == "Audio/Source"
            and props.get("node.name", "").startswith("bluez_input.6C_FB_ED_E4_CE_61.")
        )
    if matches:
        print(obj["id"])
        break
' "$1"
}

device_id=$(find_jabra device)
if [[ -z "$device_id" ]]; then
    echo "Jabra Evolve2 65 not found. Connect the headset and try again." >&2
    exit 1
fi

profile_id=$(pw-cli enum-params "$device_id" EnumProfile | awk '
    /Int / { index_value = $2 }
    /String "headset-head-unit-msbc"/ { print index_value; exit }
')
if [[ -z "$profile_id" ]]; then
    echo "Jabra mSBC call profile is unavailable. Reconnect the headset and try again." >&2
    exit 1
fi

echo "Switching Jabra to call mode (audio may briefly cut out)..."
wpctl set-profile "$device_id" "$profile_id"

source_id=""
for ((attempt = 0; attempt < 30; attempt++)); do
    source_id=$(find_jabra source)
    if [[ -n "$source_id" ]]; then
        break
    fi
    sleep 0.2
done

if [[ -z "$source_id" ]]; then
    echo "Jabra microphone did not appear. Reconnect the headset and try again." >&2
    exit 1
fi

wpctl set-default "$source_id"
wpctl set-volume "$source_id" 1.0
wpctl set-mute "$source_id" 0
echo "Jabra microphone is now the default, unmuted at 100%."
wpctl get-volume "$source_id"
