cmdline
cdrom
lang en_US.UTF-8
keyboard us
timezone Etc/UTC --utc
rootpw --lock
ignoredisk --only-use=vda
zerombr
bootloader --location=mbr --boot-drive=vda
part / --fstype=ext4 --ondisk=vda --size=6144 --grow
poweroff
%packages
@^minimal-environment
openssh-server
%end
