# 04 — Formato de projeto

## Estrutura
```text
MeuJogo/
  krust.toml
  scenes/main.kscene
  scripts/gameplay/
  assets/textures/
  assets/sprites/
  assets/atlases/
  assets/fonts/
  assets/audio/
  assets/generated/
  import/*.kasset.json
  build/
  .krust/
```
build/ e .krust/ são locais e ignorados pelo Git. Receitas em import/ podem ser versionadas.

## Manifest
krust.toml descreve nome, versão de formato, cena inicial, janela, render profile e caminhos relativos. Preferências da máquina ficam fora do projeto.

## Cena
.kscene é texto legível e estável em diffs. IDs persistentes não dependem do nome exibido. Serialização determinística evita ruído no Git.

## Fonte e compilado
Separar receita/fonte reproduzível, asset compilado otimizado e preview opcional. A UI esconde detalhes técnicos, mas permite inspecionar a fonte em modo avançado.

## Segurança
Caminhos relativos à raiz do projeto. Não sobrescrever silenciosamente. Gerar em área controlada e fazer rename atômico após validação. Formatos binários têm versão. Nunca persistir segredos.
