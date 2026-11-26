# Scripts do Luna

- `dev-container.sh '<comando>'`: roda o comando num contentor `archlinux:latest` com o repo montado em `/repo/luna`,
  Xvfb em `:99` e openbox ligados. Cache do cargo em `$MOON_ISO_DATA/cargo`, alvo de build em
  `$MOON_ISO_DATA/luna-target`, capturas em `$MOON_ISO_DATA/luna-shots` (padrao `/mnt/Data/Apps/moonlight-iso`).
  Ex.: `luna/scripts/dev-container.sh 'cargo test && cargo build --release'`.
- `shot.sh <pt_BR|en> <arquivo.png>`: sobe o `luna` no X com `renderer = "software"`, config e HOME temporarios,
  espera e salva a tela com `xwd` + `magick`. Roda dentro do contentor:
  `luna/scripts/dev-container.sh 'scripts/shot.sh pt_BR /shots/pt_BR.png'`.
