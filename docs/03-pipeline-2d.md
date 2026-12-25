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
Convenção atual do renderer: X cresce para a direita e Y para baixo. SpriteDraw.position representa o canto superior esquerdo; size define largura e altura em unidades de mundo. A rotação é em radianos e ocorre ao redor do centro do sprite. source é um retângulo UV normalizado, independente das coordenadas de mundo.

Camera2D.position é o centro da câmera, zoom escala os eixos e viewport define as dimensões em pixels. A conversão mundo/tela usa o centro do viewport como origem visual. Coordenadas NDC são geradas pelo backend WGPU após a conversão para tela.

## Renderização
1. Coletar sprites visíveis.
2. Transformar vértices locais para mundo e câmera.
3. Ordenar por camada e z-index estável.
4. Agrupar por textura/atlas.
5. Enviar quads ao backend.
6. Compor alpha e tint.
7. Disponibilizar captura de viewport.

Evitar draw call por sprite. Batching e atlas pertencem ao caminho normal.

## Integração inicial com runtime

`krust-runtime::build_scene_batches` recebe bindings visuais explícitos por `EntityId`, aplica posição, rotação e escala da entidade e produz batches ordenados para `krust-render`. Entidades sem binding não são desenhadas; IDs de textura precisam estar registrados no backend. `RuntimeSession::render` envia esses batches ao contrato `Renderer`, com tamanho de frame explícito e erros separados para sessão, preparação da cena e backend. O teste de integração usa `NullRenderer`, sem GPU. A resolução automática de assets e o componente persistente `SpriteRenderer` ainda não existem.

## Backend atual
WgpuRenderer é um backend offscreen baseado em WGPU 0.19. Não cria janela nem apresenta uma surface. As texturas RGBA8 são registradas explicitamente por ID com register_texture_rgba8; o ID 0 é uma textura branca padrão. O sampler atual usa nearest-neighbor. O renderer aceita batches ordenados, aplica tint e alpha, permite redimensionar o alvo e expõe capture_rgba8() após um frame renderizado. A captura retorna pixels RGBA8 em ordem top-to-bottom, sem padding entre linhas.

NullRenderer permanece disponível para testes headless sem GPU. A inicialização e execução do WGPU ainda precisam de validação em hardware real; não assumir compatibilidade com GPUs antigas sem medir.

## Pixel art
- Nearest-neighbor e linear como opções explícitas; o backend WGPU atual usa nearest.
- Preservar alfa e dimensão da fonte.
- Snap-to-pixel opcional; ainda não implementado.
- Mostrar resolução real e escala no editor.
- Limites de textura dependem do backend e geram diagnóstico legível.

## Animação posterior
Spritesheet define frame width/height, animações nomeadas, FPS, loop, eventos por frame e pivô. Esqueleto 2D adiciona bones hierárquicos, transforms e tracks de keyframes. Não bloquear o MVP com rigging.
