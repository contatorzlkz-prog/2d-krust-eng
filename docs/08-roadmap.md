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
| M8 | Persistência de projeto/cenas | criar/abrir projeto, abrir/salvar cena, estado dirty e salvamento MCP seguro |

## Sequência
```text
M0 -> M1 -> M2 -> M3 -> M4 -> M5
                 |                |
                 +--------------> M6 -> M7 -> M8 -> M9 -> M10
```

## Estado de implementação
- M0: workspace e CI configurados.
- M1: base de matemática, IDs, cena e serialização implementada. Comandos tipados e undo/redo foram entregues posteriormente no M7; sistema genérico de componentes continua pendente.
- M2: importação PNG RGBA8, recipes de spritesheet versionadas/validadas e atlas shelf determinístico implementados. Formatos adicionais e integração no editor pendentes.
- M3: câmera 2D, ordenação, batching, backend Null e backend WGPU offscreen implementados. Captura RGBA8 em RAM com limite de 256 MiB. Testes CPU-only cobrem geometria, UVs, câmera, rotação, dimensões não positivas e rejeição de valores não finitos. Inicialização de adaptador e apresentação ainda precisam de validação em GPU real.
- M4: runtime com sessão Play/Stop isolada, passo fixo, limite de catch-up, input por teclado e exemplo headless. Integração completa de assets e componentes persistentes ainda pendente.
- M5: janela nativa `winit`, surface WGPU, overlay egui e docking egui_dock implementados. Viewport renderiza a cena; Hierarchy cria/seleciona/exclui entidades; Inspector edita nome e Transform; Play/Stop usa cópia isolada do runtime. CI #96 passou em formatação, compilação, testes e Clippy. Validação visual em GPU real continua pendente.
- M6: crate `krust-mcp` adicionada com servidor `rmcp` por stdio e ferramentas somente de leitura `project_get_info`, `project_tree`, `scene_inspect` e `read_diagnostics`. Há limites de tamanho/profundidade e confinamento de caminhos à raiz. CI do commit `b2242ac` passou em formatação, compilação, testes e Clippy. Handshake e chamadas com clientes MCP reais ainda não foram validados. A versão mínima do Rust do workspace passou para 1.88 por exigência do SDK rmcp 3.x.

## M7 — implementação concluída; validação externa pendente
A base de domínio está implementada: `SceneCommand` fornece mutações tipadas para criar/excluir entidades e editar nome/transform; `SceneHistory` aplica undo/redo, limita o histórico a 256 operações e agrupa edições contínuas da mesma propriedade. Hierarchy e Inspector usam essa API; Undo/Redo está na barra superior e a seleção acompanha criação/exclusão ao desfazer e refazer. CI #117 passou em formatação, compilação, testes e Clippy.

A fundação do contrato IPC está em `krust-ipc`: envelopes versionados com correlação por request ID, requests/responses tipados e frames JSON delimitados por newline com limite de 8 MiB. O socket Unix usa permissões 0600; o named pipe Windows usa DACL restrita e rejeita clientes remotos. Os jobs Windows e Linux do CI #149 passaram. O editor inicia o servidor IPC em thread separada e encaminha pedidos para a thread da UI via `EventLoopProxy` e canal de resposta. O processo `krust-mcp` agora atua como cliente IPC: status, criação/exclusão, edição de nome/transform, undo/redo e Play/Stop são expostos como tools MCP e encaminhados ao editor ativo. As mutações passam por `SceneHistory`; no Unix, o cliente valida o diretório privado e o tipo do socket, e o servidor recupera sockets obsoletos somente após verificar que são sockets recusando conexão e revalidar device/inode. Checkpoints e captura de viewport estão integrados ao editor e às tools MCP; detalhes e limites estão descritos no parágrafo de conclusão do M7.

A exclusão de entidade é documentada como operação destrutiva que exige solicitação/confirmação do usuário. O CI #169 passou nos jobs Linux (formatação, check, testes e Clippy do workspace) e Windows (formatação, check, testes e Clippy de `krust-ipc`). Testes MCP cobrem metadados de capacidade, endpoint ausente e uma troca IPC Unix completa com servidor simulado, incluindo correlação do request ID e interpretação do status. Essa integração testa o cliente e o transporte, mas não substitui uma sessão com o editor real nem handshake/chamadas com ChatGPT ou Claude. Checkpoints em memória agora capturam a cena base, seleção e histórico Undo/Redo; `editor_create_checkpoint` retorna um ID e `editor_restore_checkpoint` restaura o snapshot e encerra o Play ativo. O editor mantém até 16 checkpoints recentes, com limite de 8 MiB por cena; IDs expirados ou inválidos são rejeitados. A captura de viewport em RAM agora copia o frame da cena para um alvo offscreen no mesmo ciclo de renderização, faz readback RGBA8 e reduz a imagem para no máximo 512×512 antes de responder via IPC/MCP. A captura exclui a camada de painéis egui e usa o último frame renderizado. O limite de frame IPC foi elevado para 8 MiB para transportar imagens limitadas. Testes CPU cobrem a redução da captura, proporção, bytes RGBA, ausência de upscale e frames inválidos. O CI #202 passou nos jobs Linux e Windows, incluindo formatação, compilação, testes e Clippy no workspace (Linux) e validação de `krust-ipc` (Windows). A implementação do marco está concluída no código; ainda é necessária validação ponta a ponta com GPU/editor real e clientes MCP reais.


## M8 — implementação em andamento

A especificação permanece em docs/10-m8-persistencia.md. Já existe a crate krust-project com manifest TOML tipado/versionado, criação/abertura de projeto, validação de caminhos, leitura e salvamento de cenas .kscene com limite de 8 MiB e substituição atômica multiplataforma. O editor ganhou tela inicial para criar/abrir projeto por caminho, revisão dirty/saved, botão Salvar e confirmação ao fechar com alterações. Undo/Redo, mutações da UI/MCP e restore de checkpoint atualizam a revisão; Play/Stop não marca dirty. IPC/MCP têm editor_save_scene sem caminho arbitrário e status dirty/caminho. Ainda faltam Save As com confirmação de sobrescrita, abertura de outras cenas e confirmação ao trocar projeto/cena. O CI Windows já validou a crate de persistência (check, testes e Clippy); o CI Linux do workspace e os testes integrados ainda estão em execução. O marco não está concluído e ainda exige validação manual no Windows.
