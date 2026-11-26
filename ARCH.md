# ARCH.md: Luna

Arquitetura do Luna, a interface que roda no lugar do Moonlight puro na Arch Luna (`luna/`). Segue
`harness/arch-format.md`. O freio é `tests/test_architecture.py`. Onde código e este documento discordarem, este
documento diz o que vale.

## Camadas

| camada | pasta/arquivos | responsabilidade | proibido |
|---|---|---|---|
| Core (estado, telas, intenções) | `luna/src/core/` | estado da UI, telas, intenções (`Action`), regras (parear, jogar, overlay); puro | I/O, `Command`, `zbus`, `slint`, `std::fs`, `std::process`, `std::net`; importar qualquer outra camada |
| Entrada | `luna/src/input/`: `input/mod.rs` (gilrs thread), `input/pad.rs` (gamepad map), `input/repeat.rs` (direction repeat), `input/hold.rs` (Select+Start hold) | gilrs e teclado viram ações do core (`Up/Down/Left/Right/Accept/Back/TabPrev/TabNext/Menu`); detector de Select+Start 2 s | `slint`, `zbus`, `Command`; estado de tela |
| Efeitos (um módulo por efeito) | `luna/src/effects/`: `network.rs`, `bluetooth.rs`, `audio.rs`, `display.rs`, `moonlight.rs`, `vault.rs`, `power.rs`, `diag.rs` | I/O do sistema (NetworkManager, BlueZ, pactl, xrandr, moonlight, cofre, logind); recebe pedido do core e devolve evento | `slint`; importar `ui_bridge` ou `input`; desenhar tela |
| Ponte de desenho | `luna/src/ui_bridge.rs` e `luna/ui/*.slint` | única que importa `slint`; desenha o estado do core, traduz eventos de tela em intenções, controla a janela X11 | I/O de sistema, `Command`, `zbus`, regra de negócio (fica no core) |
| Config | `luna/src/config.rs` | lê `/etc/luna/config.toml` (ou `LUNA_CONFIG`) e `~/.config/luna/prefs.toml`; escrita atômica das prefs | efeitos; lógica de tela; core |
| Entrada do processo | `luna/src/main.rs` | liga as peças (config, core, input, efeitos, ponte) e roda o laço | regra de negócio; I/O direto |

A camada de desenho é a única que pinta tela. Quem precisa de desenho pede a ela.

## Direção de dependência

Permitida, de cima para baixo: `main.rs` → `ui_bridge`, `input`, `effects`, `config` → `core`. Efeitos e entrada
importam do core só os tipos de pedido e de evento. `config.rs` não importa efeitos nem core: recebe e devolve
valores.

Proibida: `core` importar qualquer módulo fora de `core/`; `effects` importar `ui_bridge` ou `input`; `input`
importar `effects` ou `ui_bridge`; qualquer módulo importar `main.rs`; `luna/src/` importar `tests/` ou a pasta
do harness. Ciclo entre camadas diferentes é proibido. Ciclo dentro de uma camada só com motivo declarado no
arquivo.

## Dono único por efeito

Quem produz o efeito é o dono; o resto pede a ele.

| efeito | dono | como se pede |
|---|---|---|
| desenho de tela (Slint) | `ui_bridge.rs` | o core emite estado; a ponte redesenha |
| janela X11 (mapear, topo, foco, `_NET_ACTIVE_WINDOW`) | `ui_bridge.rs` | sinal do core via ponte |
| Moonlight (`list`, `pair`, `stream`, `quit`) | `effects/moonlight.rs` | `Command` (allowlist) |
| Wi-Fi (NetworkManager, `org.freedesktop.NetworkManager`) | `effects/network.rs` | D-Bus (allowlist) |
| Bluetooth (BlueZ, `org.bluez`) | `effects/bluetooth.rs` | D-Bus (allowlist) |
| áudio (`pactl -f json`, `wpctl`; absorve `moon-audio` na fatia 15) | `effects/audio.rs` | `Command` (allowlist) |
| tela/HDMI (`moon-display`, `xrandr --query`) | `effects/display.rs` | `Command` (allowlist) |
| cofre no pendrive (`moon-usb up/down`, `conf.tar.enc`) | `effects/vault.rs` | `Command` (allowlist) para `moon-usb`; escrita do arquivo própria |
| desligar (logind `PowerOff`) | `effects/power.rs` | D-Bus `org.freedesktop.login1` (allowlist) |
| diagnóstico (`moon-diag`, fatia 19) | `effects/diag.rs` | `Command` (allowlist) |
| formatação de caminho de config e prefs | `config.rs` | função de caminho a partir de `LUNA_CONFIG` e do HOME |
| persistência das prefs (`prefs.toml`) | `config.rs` | escrita atômica (`.tmp`, depois rename) |
| texto ao usuário (i18n) | `.po` via `@tr` em `luna/ui/*.slint` | nenhum texto no Rust; erro é enum traduzido no `.slint` |

Regra do freio: `Command::new` só nos donos `moonlight`, `audio`, `display`, `vault` e `diag`; `zbus` só nos donos
`network`, `bluetooth` e `power`; `slint` só em `ui_bridge.rs`. Criar um segundo lugar que produz um efeito
exige mudar o dono antes; cópia só como exceção declarada no arquivo, com o motivo.

## Eventos

| evento | emissor | transporte | consumidor | dono |
|---|---|---|---|---|
| `ConfigDirty` | `effects/bluetooth.rs`, `effects/network.rs` (conexão ok), `effects/audio.rs`, `effects/display.rs` (pref), `effects/moonlight.rs` (pareado ok) | canal até o laço de `main.rs` | core marca sujo; `effects/vault.rs` salva (autosave com debounce de 3 s, com senha em memória) | `vault.rs` (salvar) |
| `OverlayRequested` | `input` (Select+Start segurados 2000 ms) | canal até `main.rs` | core (liga a janela do overlay só com stream rodando) | core |
| controle conectado/desconectado (contagem) | `input` (gilrs, hotplug) e `effects/bluetooth.rs` | canal até `main.rs` | core (contagem exposta ao core, política da fatia 14) | core |
| fim de stream | `effects/moonlight.rs` (processo saiu) | canal até `main.rs` | core (volta para a tela de apps com foco no app jogado) | core |

Regra: sinal só acorda; o estado vem por releitura do dono. O consumidor não confia no payload do sinal para
decidir o estado.

## Estado vivo no tmux

Não se aplica: o Luna não usa tmux. A sessão é `moon-session` sobre openbox (ver Ciclo de vida de sessão).

## UI

- Foco, cursor e ativo são coisas separadas: foco é quem recebe a ação (glow `#3C96FF`); cursor é a posição no
  teclado virtual; ativo é o item escolhido (aba, host, app).
- Foco nunca se perde ao trocar de tela.
- Estilo é função do estado (`estilo(estado)`), não estado guardado no widget.
- Cores vêm dos tokens em `luna/ui/theme.slint`; ícones Lucide (ISC) em `luna/ui/icons/`.
- App único em tela cheia, sem esquema de janelas. O wallpaper é o fundo do app.

## Ciclo de vida de sessão

- Boot: `moon-session` sobe o openbox, roda `moon-display auto` e entra em `while :; do luna; sleep 1; done`.
  Até a fatia 19, o caminho antigo (`moon-start`, Meta+P) segue funcionando.
- Com `moonlight/conf.tar.enc` no pendrive, a tela de senha vem antes de rede e hosts. Sem rede em 10 s
  (config), abre Wi-Fi (pulável) e depois Início.
- Stream: a janela do Luna se esconde (`run_event_loop_until_quit`) e reaparece com foco no app ao fim do processo
  `moonlight`. O overlay é opaco; o stream segue por trás.
- Desligar: salva se houver senha em memória, depois pede `PowerOff` ao logind.

## Adaptadores de agente

Não se aplica: o Luna não tem agente de IA em runtime.

## Config e estado

| arquivo | dono do formato | escritores |
|---|---|---|
| `/etc/luna/config.toml` (ou `LUNA_CONFIG`) | `config.rs` | instalado pelo `iso/build.sh`; só leitura em runtime |
| `~/.config/luna/prefs.toml` | `config.rs` | `config.rs` (escrita atômica) |
| `~/.config/Moonlight Game Streaming Project/Moonlight.conf` (QSettings, array `hosts`; `srvcert` = pareado) | `effects/moonlight.rs` (leitura) | `moonlight` (pareamento e hosts); `iso/build.sh` (valores iniciais: `gamepadmouse=false`, `backgroundgamepad=false`) |
| perfis Wi-Fi (`/etc/NetworkManager/system-connections`) | `effects/network.rs` (D-Bus) | NetworkManager |
| pareamentos BT (`/var/lib/bluetooth`) | `effects/bluetooth.rs` (D-Bus) | BlueZ |
| `moonlight/conf.tar.enc` na partição Ventoy | `effects/vault.rs` | só `vault.rs` |

Requisito duro do cofre (decidido por Rafael em 26/11, épico 4):

- Formato idêntico ao `openssl enc -aes-256-cbc -pbkdf2 -iter 600000` (`Salted__` + sal de 8 bytes, PBKDF2-HMAC-SHA256,
  32 de chave + 16 de IV).
- Conteúdo: Wi-Fi (NM), pareamentos BT (BlueZ), hosts e pareamento do Moonlight, prefs do Luna (idioma, texto,
  áudio, tela).
- Texto claro nunca no pendrive. Senha só em memória (`Zeroizing`), nunca em argv, env ou arquivo.
- Salvar: tar dos mesmos caminhos → `.tmp` → `sync` → cópia para `.bak` → `rename`.
- Restaurar: decifra em memória e extrai só `etc/NetworkManager/system-connections`,
  `root/.config/Moonlight Game Streaming Project`, `var/lib/bluetooth` e `root/.config/luna`; recusa caminho
  absoluto e `..`.
- O arquivo tem que abrir e continuar abrindo no PC com `openssl enc -d -aes-256-cbc -pbkdf2 -iter 600000`.
- Senha pedida no boot dentro do app (teclado virtual, com "Pular"). Primeira vez cria a senha (duas vezes).
- Sem pendrive (PXE): devolve `Unavailable`, sem erro; o app funciona sem o cofre.

## Idioma e contratos

- Código, identificadores e comentários em inglês (padrão do projeto).
- Exceção declarada: a documentação do repo (`ARCH.md`, `README.md`, `BACKLOG.md`) em pt-BR, porque é a língua do
  dono do projeto.
- Textos ao usuário em pt-BR (principal) e en, por `@tr` no `.slint`, `.po` embutido em
  `i18n/pt_BR/LC_MESSAGES/luna.po`. Nenhum texto nasce no Rust.
- Contratos externos ficam como string e não mudam sem migração: chaves de config (`moonlight_bin`, `renderer`,
  `gamepadmouse`, `backgroundgamepad`), variáveis de ambiente (`LUNA_CONFIG`, `LUNA_DEBUG_OVERLAY`, `MOON_USB`,
  `MOON_ROOT`, `MOON_ISO_DATA`), rótulos de formato (`Salted__`, `srvcert`, `hostname`, `hosts`).

## Dívidas conhecidas

| dívida | motivo | direção da correção |
|---|---|---|
| `moon-tui`, `moon-start`, `moon-save`, atalhos Meta+P, Menu e Ctrl+Alt+M, pacotes `rofi` e `xterm` em `iso/build.sh` | caminho antigo segue ativo até o Luna assumir a sessão (fatias 8 a 18) | remover na fatia 19; sem freio (é shell, fora de `luna/src`) |
| `moon-audio` em `iso/build.sh` | absorvido por `effects/audio.rs` | remover na fatia 15; sem freio (shell) |
| teclas de volume e brilho e F9 no openbox | segundo dono declarado de volume (o dono é `effects/audio.rs`) | mover para o Luna com o overlay (fatia 16); sem freio (openbox) |

## Manutenção

- Mudou camada, dono, evento ou dívida, este arquivo muda no mesmo commit do código.
- A migração que fecha uma dívida tira a linha daqui e, se houver, a linha da allowlist do freio no mesmo commit.
- A lista de dívidas só encolhe. Exceção nova exige linha nova com motivo e direção.
- O freio `python3 -m unittest tests/test_architecture.py -v` reprova se faltar este arquivo, uma seção mínima
  ou a ordem delas, se um módulo de `luna/src/` não estiver citado aqui, se `slint` aparecer fora de
  `ui_bridge.rs`, se `Command::new` ou `zbus` aparecer fora dos donos, ou se um dono da allowlist não estiver
  citado aqui.
- O freio cobre só `luna/src/`. Shell (`iso/*.sh`) e openbox ficam declarados na tabela de dívidas até a
  fatia correspondente.
