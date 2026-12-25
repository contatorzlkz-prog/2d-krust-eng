# 03 — Pipeline 2D

## Cena
Árvore de nós com IDs estáveis. Cada nó tem nome, pai, ordem e componentes. A memória pode usar arrays planos, mantendo parent/children como relações explícitas.

Componentes iniciais:
- Transform2D: posição, rotação, escala e pivô.
- SpriteRenderer: asset, região UV, tint, ordem de desenho.
- Camera2D: centro, zoom e viewport.
- CanvasLayer: camada de UI/paralaxe.
- Visibility: visibilidade e herança.
- AnimationPlayer: posterior.

## Coordenadas
Definir convenção única antes do renderer. Recomendação inicial: X para direita, Y para baixo em espaço de tela, rotação em radianos e pixels como unidade de importação. Câmera converte mundo para viewport. Não confundir coordenadas do mundo com coordenadas UV.

## Renderização
1. Coletar sprites visíveis.
2. Transformar vértices locais para mundo e câmera.
3. Ordenar por camada e z-index estável.
4. Agrupar por textura/atlas.
5. Enviar quads ao backend.
6. Compor alpha e tint.
7. Disponibilizar captura de viewport.

Evitar draw call por sprite. Batching e atlas pertencem ao caminho normal.

## Backend
Escolher no primeiro marco de render conforme compatibilidade, peso e suporte real. Não assumir que WGPU cobre GPUs antigas sem medir. Backend nulo deve permitir testes headless.

## Pixel art
- Nearest-neighbor e linear como opções explícitas.
- Preservar alfa e dimensão da fonte.
- Snap-to-pixel opcional.
- Mostrar resolução real e escala no editor.
- Limites de textura dependem do backend e geram diagnóstico legível.

## Animação posterior
Spritesheet define frame width/height, animações nomeadas, FPS, loop, eventos por frame e pivô. Esqueleto 2D adiciona bones hierárquicos, transforms e tracks de keyframes. Não bloquear o MVP com rigging.
