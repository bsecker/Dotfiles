# Vibe-coded hack to use the line-in speaker as the right side audio and the line-out speaker as the left side.
# Fixing my accidental purchase of a stereo splitter (instead of mono) with software :D 
# TODO: buy actual mono splitter and remove this

{ pkgs, ... }:
{
  # Retask this desktop's blue Line In as Surround Out before WirePlumber
  # probes the card. Otherwise ALSA only advertises two playback channels.
  services.udev.extraRules = ''
    ACTION=="add", SUBSYSTEM=="sound", KERNEL=="controlC[0-9]*", KERNELS=="0000:00:1f.3", ATTRS{subsystem_vendor}=="0x1043", ATTRS{subsystem_device}=="0x86d4", RUN+="${pkgs.alsa-utils}/bin/amixer -c PCH sset 'Channel Mode' 4ch"
  '';

  services.pipewire.wireplumber.extraConfig."51-heos-profile" = {
    "monitor.alsa.rules" = [
      {
        matches = [ { "device.name" = "alsa_card.pci-0000_00_1f.3"; } ];
        actions.update-props."device.profile" = "output:analog-surround-40";
      }
    ];
  };

  # Present an ordinary stereo sink to applications. Each powered HEOS
  # receives its assigned channel on BOTH contacts of its stereo AUX input:
  # green = left/left, blue = right/right. Do not upmix or crossfeed.
  services.pipewire.extraConfig.pipewire."60-heos-stereo" = {
    "context.modules" = [
      {
        name = "libpipewire-module-filter-chain";
        args = {
          "node.description" = "HEOS Stereo (green left, blue right)";
          "filter.graph" = {
            nodes = map (name: { type = "builtin"; inherit name; label = "copy"; }) [
              "left" "right" "green_l" "green_r" "blue_l" "blue_r"
            ];
            links = [
              { output = "left:Out"; input = "green_l:In"; }
              { output = "left:Out"; input = "green_r:In"; }
              { output = "right:Out"; input = "blue_l:In"; }
              { output = "right:Out"; input = "blue_r:In"; }
            ];
            inputs = [ "left:In" "right:In" ];
            outputs = [ "green_l:Out" "green_r:Out" "blue_l:Out" "blue_r:Out" ];
          };
          "capture.props" = {
            "node.name" = "heos_stereo";
            "media.class" = "Audio/Sink";
            "audio.channels" = 2;
            "audio.position" = [ "FL" "FR" ];
            "priority.session" = 1100;
          };
          "playback.props" = {
            "node.name" = "heos_stereo.output";
            "target.object" = "alsa_output.pci-0000_00_1f.3.analog-surround-40";
            "node.passive" = true;
            "stream.dont-remix" = true;
            "audio.channels" = 4;
            "audio.position" = [ "FL" "FR" "RL" "RR" ];
          };
        };
      }
    ];
  };
}
