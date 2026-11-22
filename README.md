# moonlight-arch-iso

Projeto mínimo de Linux com Moonlight para rodar de forma dedicada em dispositivos: liga, abre o
Moonlight em tela cheia, sem senha, com controle (USB e Bluetooth), Wi-Fi por menu, áudio HDMI e
HDMI em espelho (padrão) ou estendido (F9). Roda ao vivo (sem instalador, sem SSH), de pendrive ou pela rede (PXE).

## Pendrive

```
iso/docker-build.sh fast                     # gera a ISO em $MOON_ISO_DATA/out
sudo dd if=<iso> of=/dev/sdX bs=4M conv=fsync status=progress
```

# PXE — Moonlight pela rede

Boot do notebook pela LAN (cabo), sem pendrive: o notebook baixa o kernel e uma imagem
Arch mínima (live, em tela cheia, só com o Moonlight) deste PC e roda tudo na RAM.

## Como funciona

- **proxyDHCP** (dnsmasq): não substitui o DHCP do roteador, só responde ao PXE com "boota daqui".
- **TFTP**: entrega o iPXE (`ipxe.efi` para UEFI, `undionly.kpxe` para BIOS).
- **iPXE → HTTP** (nginx): baixa `boot.ipxe`, kernel, initramfs e `airootfs.erofs` (~1,5 GB, vai para a RAM).
- Tudo num container só (`server/`), em rede do host, que descobre o IP da interface ao subir.
  O IP do PC é DHCP: se mudar, `docker compose restart`.
- Interface padrão `enp8s0` (cabo, rede 192.168.100.x). Outra: `PXE_IFACE=<if> docker compose up -d`.
- O HTTP escuta só no IP dessa interface, não em todas.

## Requisitos do notebook

- **Cabo de rede** (RJ45 ou adaptador USB que o firmware reconheça). PXE não roda por Wi-Fi.
- **Secure Boot desligado** (o iPXE não é assinado).
- **RAM**: pelo menos 4 GB (a imagem de ~1,5 GB é copiada para a RAM).
- Na hora de bootar, escolher "boot pela rede / PXE / IPv4" no menu de boot (F12, F10, Esc…).

## Subir

```
iso/build.sh      # roda DENTRO de um container Arch, ver cabeçalho (gera a ISO)
scripts/prepare.sh /caminho/da/iso     # extrai kernel/initramfs/imagem e confere o iPXE
docker compose up -d --build
docker logs -f pxe                                # mostra o notebook pedindo boot
```

Os dados (iPXE e a imagem) ficam em `/mnt/Data/Apps/pxe/` (`PXE_DATA`), fora da instância:
`tftp/` e `www/`. O hash do iPXE está fixado em `scripts/ipxe.sha256`.

## A imagem (`iso/build.sh`)

Perfil `baseline` do archiso + `cage` + `moonlight-qt`, drivers NVIDIA (`nvidia-open`),
Radeon e Intel, firmware de Wi-Fi e Bluetooth, fontes (`ttf-dejavu`) e os ganchos de rede
no initramfs (`archiso_pxe_common`, `archiso_pxe_http`, `mkinitcpio-nfs-utils`).
Sem instalador, sem SSH. Autologin no tty1 → `moon-start` → `startx` → `moon-session`
(`xrandr` + `openbox` em tela cheia, sem moldura → `moonlight`). Áudio por PipeWire
(`sof-firmware` para o DSP Intel de notebooks recentes).
Sem rede cabeada, `moon-start` abre o `nmtui` para escolher um Wi-Fi.

**Vídeo (HDMI):** com duas ou mais telas, `moon-display auto` espelha na maior resolução em comum
(ou com escala, se não houver nenhuma); **F9** alterna entre espelho e estendido.
O desenho em X11 (e não Wayland/`cage`) é justamente porque o `cage` não espelha.

**Gerar a ISO:** `iso/docker-build.sh` (final, lzma, do zero, uns 7 min) ou `iso/docker-build.sh fast`
(teste, lz4, reaproveita o cache de pacotes, uns 3 min, ISO maior). Roda num container Arch
(`archlinux:latest`, `--privileged`), sem depender do host. Dados em `/mnt/Data/Apps/moonlight-iso/`
(`out/`, `work/` — do root, apague por container —, `pkgcache/`).

## Limites conhecidos

- Espelho/estendido e áudio **só foram testados com saídas simuladas** (`xrandr` de mentira, servidor
  de áudio sem placa). O resultado real depende do notebook e da tela HDMI.

- Segunda etapa do PXE de firmware (porta 4011) só se confirma no notebook real.
- Sem aceleração de vídeo por hardware, o Moonlight cai no decodificador por software.
- `nvidia-open` só serve placas Turing (GTX 16 / RTX) para cima.
