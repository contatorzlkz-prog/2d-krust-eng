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
- cargo check --workspace e testes passam no CI.
- tempo de build incremental medido.
- RAM do editor em idle e durante Play medida.
- tempo de import para imagens de referência.
- latência MCP e tamanho dos payloads medidos.
- qualidade visual revisada por capturas reais.

## Estado de implementação
- M0: workspace e CI configurados; a execução mais recente do CI passou em formatação, compilação do workspace, testes e Clippy.
- M1: base inicial de matemática e cena implementada; comandos, componentes completos e undo/redo ainda pendentes.
- M2: importação PNG RGBA8, recipes de spritesheet versionadas/validadas e atlas shelf determinístico implementados. Formatos adicionais e integração no editor pendentes.
- M3: câmera 2D, ordenação, batching, backend Null e backend WGPU offscreen implementados. O backend cria sprites texturizados, aplica tint/alpha, redimensiona o alvo e permite capturar RGBA8 em RAM com limite de 256 MiB. Testes CPU-only cobrem geometria, UVs, câmera, rotação, dimensões não positivas e rejeição de valores não finitos. A inicialização do adaptador e a apresentação gráfica ainda precisam de validação em GPU real; M3 permanece em validação.
- M4: crate `krust-runtime` adicionada com sessão Play/Stop isolada da cena de edição, loop de passo fixo configurável (60 Hz por padrão; taxa limitada entre 1 e 1.000 Hz), limite de catch-up para evitar espiral de atualização, snapshot de input por teclado (incluindo eventos de borda preservados até o próximo tick), consumo de eventos uma única vez durante catch-up e exemplo headless de movimentação. A extração `Scene` → `SpriteDraw`/batches combina transforms com bindings visuais explícitos; `RuntimeSession::render` submete os batches ao contrato `Renderer` e tem teste headless com `NullRenderer`. Resolução/importação automática de assets, componente persistente `SpriteRenderer`, janela/eventos reais e controles do editor ainda pendentes. M4 está em implementação.
- M5: janela nativa `winit` 0.29 e apresentação inicial via surface WGPU implementadas. O editor cria a surface com a mesma instância WGPU do renderer, trata resize e apresenta uma interface `egui` 0.27.2 integrada ao loop `winit` 0.29. `egui_dock` 0.12.0 fornece painéis Viewport 2D, Hierarchy e Inspector redimensionáveis/reorganizáveis; `egui-winit` encaminha eventos e `egui-wgpu` desenha o overlay usando o mesmo device/queue e surface. A barra superior está presente. Hierarchy e Inspector ainda são placeholders, o viewport não exibe cena e Play/Stop permanecem desabilitados. A integração ainda precisa passar pelo CI e ser executada em GPU real.

## Próximo passo
Executar o CI da integração completa e validar a janela em GPU real. Depois disso, M5 pode ser fechado; integração de assets, gizmos, undo/redo e persistência pertencem a incrementos posteriores do editor. Manter a UI como passe separado do renderer de jogo.
