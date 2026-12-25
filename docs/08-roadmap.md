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
- M0: workspace e CI configurados; execução do CI ainda precisa ser confirmada.
- M1: base inicial de matemática e cena implementada; comandos, componentes completos e undo/redo ainda pendentes.
- M2: importação PNG RGBA8, recipes de spritesheet versionadas/validadas e atlas shelf determinístico implementados. Formatos adicionais e integração no editor pendentes.
- M3: câmera 2D, ordenação, batching, backend Null e backend wgpu offscreen implementados no código. O backend cria sprites texturizados, aplica tint/alpha, redimensiona o alvo e permite capturar RGBA8 em RAM com limite de 256 MiB. A criação do adaptador/dispositivo e a execução gráfica ainda não foram validadas em CI nem em GPU real; integração com janela/surface e captura visual do editor ficam para M5/M7. M3 permanece em validação.

## Próximo passo
Validar formatação, compilação e testes no CI; executar teste gráfico em hardware compatível. Depois iniciar runtime M4. Não marcar marcos concluídos sem evidências de CI e execução real.
