#!/bin/sh
# Home PXE: proxyDHCP (dnsmasq) + iPXE over TFTP + HTTP (nginx) serving the kernel and the image.
# Discovers the interface IP at startup, so the PC's IP can change (it is DHCP) without editing anything.
set -eu
IFACE="${IFACE:-enp8s0}"
HTTP_PORT="${HTTP_PORT:-8088}"
CIDR=$(ip -4 -o addr show dev "$IFACE" | awk '{print $4}' | head -n1)
[ -n "$CIDR" ] || { echo "no IPv4 on $IFACE"; exit 1; }
IP=${CIDR%/*}
eval "$(ipcalc -n "$CIDR")"   # define NETWORK
echo "PXE on $IFACE: ip=$IP network=$NETWORK http=:$HTTP_PORT"

# iPXE script: loads kernel and initramfs and passes the HTTP server to archiso
cat > /www/boot.ipxe <<IPXE
#!ipxe
echo Starting Moonlight over the network ($IP)
kernel http://$IP:$HTTP_PORT/arch/boot/x86_64/vmlinuz-linux initrd=initramfs-linux.img archisobasedir=arch archiso_http_srv=http://$IP:$HTTP_PORT/ ip=dhcp net.ifnames=0 BOOTIF=01-\${mac:hexhyp}
initrd http://$IP:$HTTP_PORT/arch/boot/x86_64/initramfs-linux.img
boot
IPXE

cat > /etc/dnsmasq.conf <<CONF
port=0
log-dhcp
log-facility=-
interface=$IFACE
bind-interfaces
dhcp-range=$NETWORK,proxy
enable-tftp
tftp-root=/tftp
dhcp-userclass=set:ipxe,iPXE
pxe-prompt="PXE Moonlight",1
pxe-service=tag:!ipxe,X86-64_EFI,"iPXE (UEFI)",ipxe.efi
pxe-service=tag:!ipxe,X86PC,"iPXE (BIOS)",undionly.kpxe
dhcp-boot=tag:ipxe,http://$IP:$HTTP_PORT/boot.ipxe
CONF

cat > /etc/nginx/nginx.conf <<CONF
worker_processes 1;
pid /tmp/nginx.pid;
events { worker_connections 64; }
http {
  include /etc/nginx/mime.types;
  sendfile on;
  access_log /dev/stdout;
  error_log /dev/stderr warn;
  server { listen $IP:$HTTP_PORT; root /www; }
}
CONF
nginx
exec dnsmasq --keep-in-foreground
