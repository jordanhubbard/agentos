{ ... }:
{
  system.stateVersion = "26.05";
  boot.loader.grub.enable = false;
  boot.kernelParams = [ "console=hvc0" ];
  boot.initrd.availableKernelModules = [ "virtio_pci" "virtio_blk" "virtio_net" "virtio_console" "ext4" ];
  boot.initrd.kernelModules = [ "virtio_console" ];
  fileSystems."/" = { device = "/dev/vda"; fsType = "ext4"; };
  networking.hostName = "aos-nixos";
  networking.useDHCP = true;
  services.openssh.enable = true;
  services.openssh.settings.PasswordAuthentication = false;
  documentation.enable = false;
}
