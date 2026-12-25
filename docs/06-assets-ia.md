# 06 — Assets gerados por agentes

## Ideia
Usuário descreve a intenção. Agente transforma em receita declarativa; engine valida e converte em asset para runtime.

Exemplo: “esqueleto pixel art, frames 64×64, idle e caminhada”. 64×64 deve significar dimensões de cada frame, não necessariamente o canvas total.

## Responsabilidades
- Agente: planeja asset, escreve recipe e dados de pixels/vetores, ajusta após preview.
- Engine: valida, rasteriza, preserva alpha, cria atlas e formato interno.
- Editor: mostra preview, dimensões, animações e diagnósticos.
- Usuário: aprova ou solicita alterações.

## Exemplo ilustrativo de recipe .kasset.json
```json
{
  "schema": "krust.asset.v1",
  "kind": "sprite_character",
  "name": "skeleton",
  "canvas": { "width": 256, "height": 128 },
  "frame": { "width": 64, "height": 64 },
  "origin": "bottom_center",
  "filter": "nearest",
  "palette": ["#F1E8D4", "#35343A", "#8A8B91"],
  "animations": [
    { "name": "idle", "fps": 4, "loop": true, "frames": [0, 1] },
    { "name": "walk", "fps": 8, "loop": true, "frames": [2, 3] }
  ],
  "layers": []
}
```
Contrato ilustrativo, ainda não implementado. Schema final precisa de versão, validação e limites.

## Pipeline recomendado
1. Primitivas raster determinísticas.
2. Comandos vetoriais simples convertidos em bitmap.
3. Spritesheets declarativas geradas pelo agente.
4. Importação PNG/WebP e slicing opcional.
5. Geradores externos opcionais, sem API paga obrigatória.

Não executar Rust/JS/Python arbitrário gerado pelo agente dentro da engine. Preferir DSL/JSON limitada e validada.

## Rig posterior
Representar bones como hierarquia de nós e animações como tracks. Spritesheet vem antes do rig para manter escopo controlado.

## Validações
Dimensões positivas e limitadas; grid de frames cabe no canvas; índices válidos; nomes únicos; pivô válido; alpha correto; conversão determinística; preview reproduzível.
