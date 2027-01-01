{
  description = "nix-darwin, NixOS & Home Manager configurations";

  inputs = {
    aurora.url = "github:aurora-silicon/nixos-aurora/channel-testing";
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    nixpkgs-darwin.url = "github:NixOS/nixpkgs/nixpkgs-25.11-darwin";
    nixpkgs-unstable.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    nix-darwin.url = "github:nix-darwin/nix-darwin/nix-darwin-25.11";
    nix-darwin.inputs.nixpkgs.follows = "nixpkgs-darwin";
    home-manager.url = "github:nix-community/home-manager/release-26.11";
    home-manager.inputs.nixpkgs.follows = "nixpkgs";
    home-manager-darwin.url = "github:nix-community/home-manager/master";
    home-manager-darwin.inputs.nixpkgs.follows = "nixpkgs-darwin";
    ags = {
      url = "github:Aylur/ags";
      inputs.nixpkgs.follows = "aurora/nixpkgs";
      inputs.astal.follows = "astal";
    };
    astal = {
      url = "github:Aylur/astal";
      inputs.nixpkgs.follows = "aurora/nixpkgs";
    };
    luciole.url = "github:noctalia-dev/luciole";
    # Keep Vicinae's upstream nixpkgs pin so its Cachix builds can be reused.
    vicinae.url = "github:vicinaehq/vicinae";
    vicinae-extensions = {
      url = "github:vicinaehq/extensions";
      inputs.nixpkgs.follows = "vicinae/nixpkgs";
      inputs.systems.follows = "vicinae/systems";
      inputs.vicinae.follows = "vicinae";
    };
    zen-browser = {
      url = "github:0xc000022070/zen-browser-flake";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.home-manager.follows = "home-manager";
    };
  };
  outputs = inputs@{ self, nix-darwin, nixpkgs, nixpkgs-unstable, home-manager, home-manager-darwin, ... }:
  let
    unstableFor = system: import nixpkgs-unstable { inherit system; config.allowUnfree = true; };
    homeManagerIntegration = {
      home-manager.useGlobalPkgs = true;
      home-manager.useUserPackages = true;
      home-manager.backupFileExtension = "backup";
    };
    mkDarwinSystem = hostModule: nix-darwin.lib.darwinSystem {
      specialArgs = {
        inherit self;
        pkgs-unstable = unstableFor "aarch64-darwin";
      };
      modules = [
        ./modules/darwin/base.nix
        home-manager-darwin.darwinModules.home-manager
        homeManagerIntegration
        { home-manager.extraSpecialArgs = {
            pkgs-unstable = unstableFor "aarch64-darwin";
          };
        }
        hostModule
      ];
    };

    mkNixOSSystem = { system ? "x86_64-linux", nixpkgsInput ? nixpkgs, hostModule }: nixpkgsInput.lib.nixosSystem {
      inherit system;
      specialArgs = {
        inherit self inputs;
        pkgs-unstable = unstableFor system;
      };
      modules = [
        home-manager.nixosModules.home-manager
        homeManagerIntegration
        { home-manager.extraSpecialArgs = {
            inherit inputs;
            pkgs-unstable = unstableFor system;
          };
        }
        ./modules/nixos/base.nix
        hostModule
      ];
    };

    mkHome = { system, hostModule }: home-manager.lib.homeManagerConfiguration {
      pkgs = import nixpkgs {
        inherit system;
        config.allowUnfree = true;

      };
      extraSpecialArgs = {
        inherit inputs;
        pkgs-unstable = unstableFor system;
      };
      modules = [
        hostModule
      ];
    };
  in
  {
    # Build with: darwin-rebuild build --flake .#Benjamins-MacBook-Pro
    darwinConfigurations."Benjamins-MacBook-Pro" = mkDarwinSystem ./hosts/macos-ethon.nix;

    # Build with: darwin-rebuild build --flake .#Benjamin-Laptop-Home
    darwinConfigurations."Benjamin-Laptop-Home" = mkDarwinSystem ./hosts/macos-personal.nix;

    # Build with: nixos-rebuild build --flake .#BenjaminDesktop-NixOS
    nixosConfigurations."BenjaminDesktop-NixOS" = mkNixOSSystem {
      hostModule = ./hosts/nixos-desktop.nix;
    };

    # Preserve Aurora's nixpkgs and boot stack independently of the other hosts.
    # Build on the Mac with: nixos-rebuild build --flake .#benjamin-mac-nixos
    nixosConfigurations."benjamin-mac-nixos" = mkNixOSSystem {
      system = "aarch64-linux";
      nixpkgsInput = inputs.aurora.inputs.nixpkgs;
      hostModule = ./hosts/nixos-mac.nix;
    };

    # Build with: home-manager switch --flake .#benjamin@linux-cdds-laptop
    homeConfigurations."benjamin@linux-cdds-laptop" = mkHome {
      system = "x86_64-linux";
      hostModule = ./hosts/linux-cdds-laptop.nix;
    };
  };
}
