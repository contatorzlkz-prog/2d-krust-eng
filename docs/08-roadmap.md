# 08 — Roadmap

## Marcos
| Marco | Entrega | Critério de conclusão |
|---|---|---|
| M0 | Workspace e CI | crates mínimas compilam e testes passam |
| M1 | Math + core 2D | IDs, cena, componentes, comandos, undo e serialização testados |
| M2 | Assets | textura, import settings, recipe raster e atlas |
| M3 | Render 2D | câmera, batch de sprites, alpha, ordem e captura |
| M4 | Runtime | loop fixo, input, Play/Stop e exemplo jogável |
| M5 | UI nativa | janela, viewport, hierarchy, inspector e docking básico |
| M6 | MCP leitura | handshake, tools list, project tree, inspect e diagnostics |
| M7 | MCP escrita/visual | checkpoints, mutações tipadas, run/stop e captura |
| M8 | Animação | spritesheet, AnimationPlayer, timeline e preview |
| M9 | Exportação | build standalone com assets empacotados |
| M10 | Rig 2D | bones, tracks e deformação/sprites por osso |

## Sequência
```text
M0 -> M1 -> M2 -> M3 -> M4 -> M5
                 |                |
                 +--------------> M6 -> M7 -> M8 -> M9 -> M10
```

## Métricas
- `cargo check --workspace` e testes passam no CI.
- tempo de build incremental medido.
- RAM do editor em idle e durante Play medida.
- tempo de import para imagens de referência.
- latência MCP e tamanho dos payloads medidos.
- qualidade visual revisada por capturas reais.

## Estado de implementação
- M0: workspace e CI configurados.
- M1: base inicial de matemática e cena implementada; comandos de domínio, componentes completos e undo/redo ainda pendentes.
- M2: importação PNG RGBA8, recipes de spritesheet versionadas/validadas e atlas shelf determinístico implementados. Formatos adicionais e integração no editor pendentes.
- M3: câmera 2D, ordenação, batching, backend Null e backend WGPU offscreen implementados. Captura RGBA8 em RAM com limite de 256 MiB. Testes CPU-only cobrem geometria, UVs, câmera, rotação, dimensões não positivas e rejeição de valores não finitos. Inicialização de adaptador e apresentação ainda precisam de validação em GPU real.
- M4: runtime com sessão Play/Stop isolada, passo fixo, limite de catch-up, input por teclado e exemplo headless. Integração completa de assets e componentes persistentes ainda pendente.
- M5: janela nativa `winit`, surface WGPU, overlay egui e docking egui_dock implementados. Viewport renderiza a cena; Hierarchy cria/seleciona/exclui entidades; Inspector edita nome e Transform; Play/Stop usa cópia isolada do runtime. CI #96 passou em formatação, compilação, testes e Clippy. Validação visual em GPU real continua pendente.
- M6: crate `krust-mcp` adicionada com servidor `rmcp` por stdio e ferramentas somente de leitura `project_get_info`, `project_tree`, `scene_inspect` e `read_diagnostics`. Há limites de tamanho/profundidade e confinamento de caminhos à raiz. CI do commit `b2242ac` passou em formatação, compilação, testes e Clippy. Handshake e chamadas com clientes MCP reais ainda não foram validados. A versão mínima do Rust do workspace passou para 1.88 por exigência do SDK rmcp 3.x.

## M7 — em andamento
A primeira fundação de domínio foi adicionada: `SceneCommand` fornece mutações tipadas para criar/excluir entidades e editar nome/transform; `SceneHistory` aplica undo/redo, limita o histórico a 256 operações e agrupa edições contínuas da mesma propriedade. O editor encaminha Hierarchy e Inspector por essa API e expõe Undo/Redo na barra superior. A seleção agora acompanha criação/exclusão ao desfazer e refazer, com teste de regressão. CI #117 passou em formatação, compilação, testes e Clippy.

Ainda faltam no M7: handshake MCP com cliente real; IPC local protegido entre servidor e editor; checkpoints; ferramentas MCP de mutação tipada; integração Run/Stop e captura de viewport; validação de operações destrutivas e testes ponta a ponta. O servidor M6 permanece somente leitura até essas camadas estarem prontas.
