<p align="center">
  <img src="assets/arch-luna-logo-1200.png" alt="Arch Luna — Streaming Gaming Linux" width="560">
</p>

<h1 align="center">Arch Luna</h1>
<p align="center"><em>Streaming gaming Linux — boot, connect, play.</em></p>

> [!WARNING]
> **Everything here was created by AI.**
>
> Every script, every config, every line of this README — and even the logo — was written and
> designed by artificial intelligence, with a human steering the way. It was built with care and
> tested where it could be, but it has not been audited, and it may break, misbehave, or simply not
> fit your hardware.
>
> **Use it at your own risk.** You are free to boot it, study it, fork it, and make it yours — just
> do so knowing that no warranty comes along for the ride (see [LICENSE](LICENSE)).
> Back up what matters, keep a spare USB stick nearby, and enjoy the game. 🌙

---

**Arch Luna** (antes `moonlight-arch-iso`) é um Linux mínimo com Moonlight para rodar de forma dedicada em dispositivos: liga, abre o
Moonlight em tela cheia, sem senha, com controle (USB e Bluetooth), Wi-Fi por menu, áudio HDMI e
HDMI em espelho (padrão) ou estendido (F9). Roda ao vivo (sem instalador, sem SSH), de pendrive ou pela rede (PXE).

**É só o cliente.** O Arch Luna recebe o stream; o jogo roda em outro PC, o *host*. Para o host,
recomenda-se o [Sunshine](https://github.com/LizardByte/Sunshine) (aberto, compatível com o Moonlight).

## Pendrive

```
iso/docker-build.sh fast                     # gera a ISO em $MOON_ISO_DATA/out
sudo dd if=<iso> of=/dev/sdX bs=4M conv=fsync status=progress
```

# PXE — Moonlight pela rede

> [!CAUTION]
> **PXE é completamente experimental**: ainda não foi testado num notebook real. Para uso normal, use o pendrive.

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

Perfil `baseline` do archiso + `openbox` + `rofi` + `moonlight-qt`, drivers NVIDIA (`nvidia-open`),
Radeon e Intel, firmware de Wi-Fi e Bluetooth, fontes (`ttf-dejavu`) e os ganchos de rede
no initramfs (`archiso_pxe_common`, `archiso_pxe_http`, `mkinitcpio-nfs-utils`).
Sem instalador, sem SSH. Autologin no tty1 → `moon-start` → `startx` → `moon-session`
(`xrandr` + `openbox` em tela cheia, sem moldura → `moonlight`). Áudio por PipeWire
(`sof-firmware` para o DSP Intel de notebooks recentes).
Sem rede cabeada, `moon-start` abre o `nmtui` para escolher um Wi-Fi.

**Vídeo (HDMI):** com duas ou mais telas, `moon-display auto` espelha na maior resolução em comum
(ou com escala, se não houver nenhuma); **F9** alterna entre espelho e estendido.
O desenho em X11 (e não Wayland/`cage`) é justamente porque o `cage` não espelha.

**Teclas de mídia:** volume e mudo (`XF86Audio*`) vão para o `wpctl` na saída padrão, com teto de 150%;
brilho (`XF86MonBrightness*`) vai para o `brightnessctl`. Funcionam com o Moonlight em tela cheia.

**Menu (Meta+P, tecla Menu ou Ctrl+Alt+M):** abre o `moon-tui` (rofi, em janela comum): Áudio (saída, perfil HDMI, volume), Tela/HDMI (espelhar, estender, só uma saída), Wi-Fi (`nmtui`), Bluetooth (conectar/parear), fechar e desligar. Abre como janela, sem depender de grab do Moonlight. Se o teclado estiver preso pelo Moonlight, Ctrl+Alt+Shift+Z solta.
**Configuração salva (cifrada):** Wi-Fi, pareamentos do Moonlight e Bluetooth ficam em `moonlight/conf.tar.enc`
na partição Ventoy (a que tem a ISO), cifrados com AES-256 e PBKDF2 (600 mil iterações). No boot, `moon-start`
pede a senha (3 tentativas; Enter vazio pula). Ao Desligar e ao Fechar Moonlight grava só se a senha do boot
estiver em memória; senão pula em silêncio. A opção "Salvar configuração" do menu sempre pede senha quando
não há a do boot: a atual (conferida antes de gravar) se já existe configuração, ou uma nova (duas vezes) na primeira vez.
Cada gravação passa pelo `.tmp` e guarda a versão anterior em `conf.tar.enc.bak`. Texto claro nunca vai para o pendrive.
Senha esquecida = configuração perdida (não há recuperação). Não vale no PXE, que não tem pendrive.
Para abrir no PC (numa pasta vazia):

```
openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000 -in conf.tar.enc | tar t    # lista; use tar x para extrair
```

Bluetooth > Parear: a busca roda em segundo plano (60s) e a lista abre na hora; "Atualizar lista" relê os aparelhos. Só aparecem aparelhos com nome; "Mostrar também sem nome" fica no fim. Cada comando do `bluetoothctl` tem tempo limite (pareamento 30s, conexão 15s); falha mostra a mensagem e volta ao menu.

**Moonlight (padrões):** pt-BR, 4K 60 fps, HEVC, 150 Mbps, frame pacing ligado, `capturesyskeys=0` (o grab não engole teclas de sistema, como volume e brilho) (`Moonlight.conf` em `iso/build.sh`).

**Gerar a ISO:** `iso/docker-build.sh` (final, lzma, do zero, uns 7 min) ou `iso/docker-build.sh fast`
(teste, lz4, reaproveita o cache de pacotes, uns 3 min, ISO maior; `work/` é limpo a cada build, senão o
mkarchiso pula etapas da rodada anterior e não gera ISO). Roda num container Arch
(`archlinux:latest`, `--privileged`), sem depender do host. Dados em `/mnt/Data/Apps/moonlight-iso/`
(`out/`, `work/` — do root, apague por container —, `pkgcache/` — o cache de pacotes, reaproveitado nos dois modos).
A ISO sai como `arch-luna-<data>-x86_64.iso` (label `ARCHLUNA_<ano><mês>`). Logo em `assets/` (`arch-luna-logo.png` com fundo transparente; `-original.jpg` é a fonte).

## Limites conhecidos

- Espelho/estendido e áudio **só foram testados com saídas simuladas** (`xrandr` de mentira, servidor
  de áudio sem placa). O resultado real depende do notebook e da tela HDMI.

- Segunda etapa do PXE de firmware (porta 4011) só se confirma no notebook real.
- Sem aceleração de vídeo por hardware, o Moonlight cai no decodificador por software.
- `nvidia-open` só serve placas Turing (GTX 16 / RTX) para cima.
