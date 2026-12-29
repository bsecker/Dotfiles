{ config, lib, pkgs, ... }:
let
  profile = config.dotfiles.zen.catppuccinProfile;
  theme = pkgs.fetchFromGitHub {
    owner = "catppuccin";
    repo = "zen-browser";
    rev = "c855685442c6040c4dda9c8d3ddc7b708de1cbaa";
    hash = "sha256-5A57Lyctq497SSph7B+ucuEyF1gGVTsuI3zuBItGfg4=";
  };
  files = [ "userChrome.css" "userContent.css" "zen-logo-mocha.svg" ];
in
{
  options.dotfiles.zen.catppuccinProfile = lib.mkOption {
    type = lib.types.nullOr lib.types.str;
    default = null;
    description = "Existing Zen profile directory name under $XDG_CONFIG_HOME/zen to theme with Catppuccin Mocha (Mauve).";
  };

  config = lib.mkIf (profile != null) {
    xdg.configFile = lib.genAttrs (map (file: "zen/${profile}/chrome/${file}") files)
      (target: { source = "${theme}/themes/Mocha/Mauve/${baseNameOf target}"; })
      // {
        "zen/${profile}/user.js".text = ''
          user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);
        '';
      };
  };
}
