# 09 — Decisões técnicas e stack oficial

Este documento registra as escolhas padrão da Krust 2D. Uma mudança exige atualizar este ADR e justificar custo, compatibilidade e impacto de build. Não trocar tecnologia por preferência momentânea.

## 1. Linguagem e build

| Área | Escolha | Motivo |
|---|---|---|
| Engine/editor/runtime/MCP | Rust stable, edition 2021 no início | Ecossistema maduro e compatibilidade ampla |
| Build | Cargo + workspace | Cache e compilação incremental por crate |
| Lints | Clippy + rustfmt + deny warnings no CI quando estável | Qualidade consistente |
| Serialização | serde | Ecossistema interoperável |
| Manifest do projeto | TOML | Legível para configuração humana |
| Cenas e receitas | JSON versionado no MVP | Fácil para agentes e ferramentas; migrar para formato compacto só com benchmark |

Não prometer “compilação instantânea”. O objetivo é reduzir recompilações: crates pequenas, dependências bem direcionadas, evitar macros/proc-macros pesadas e separar editor do runtime.

## 2. Janela, interface e viewport

**Escolha inicial:** winit para janela/eventos + egui para interface + egui_dock para painéis redimensionáveis/dockáveis.

**Renderização:** wgpu como backend principal, isolado atrás de uma trait Renderer. Manter backend Null para testes/headless. A compatibilidade com GPUs antigas será medida no marco M3; não anunciar suporte OpenGL 2.1 como garantido. Se wgpu não atender ao hardware-alvo, avaliar backend alternativo sem reescrever core/editor.

Motivos:
- winit é focado em janela e input, sem impor UI.
- egui permite construir o editor em Rust, sem WebView ou Electron.
- egui_dock fornece a organização de painéis necessária.
- wgpu oferece caminho moderno e multiplataforma, mas adiciona custo de compilação e requisitos de GPU; por isso fica isolado.

A UI do editor e o renderer do jogo são camadas separadas. O renderer do jogo não deve depender de widgets do egui.

## 3. Dados, arquivos e assets

| Necessidade | Escolha inicial |
|---|---|
| JSON/schema | serde + serde_json |
| Manifest TOML | toml |
| Imagens | image, com formatos habilitados explicitamente |
| Monitorar alterações externas | notify, apenas quando necessário |
| Hash/cache de assets | blake3 |
| Erros | thiserror nas bibliotecas; anyhow apenas na borda de aplicação |
| Logging interno | tracing + tracing-subscriber, com painel de diagnóstico no editor |

O importador converte arquivos de origem para um formato interno versionado. Não inventar formato binário antes de medir gargalos. Cache é descartável e regenerável.

## 4. Linguagem de programação dos jogos

**Escolha: Luau para scripts de gameplay**, hospedado dentro do runtime Rust.

O que o agente poderá programar:
- comportamento de personagens e inimigos;
- regras de jogo, inventário, missões e interações;
- controles, habilidades, triggers e lógica de UI;
- scripts de componentes e sistemas permitidos.

O que permanece em Rust:
- renderer, física base, sistema de assets, scene graph, editor, runtime, importadores e APIs de engine;
- módulos nativos de alto desempenho;
- integração de plataforma.

Por que Luau:
- sintaxe acessível e familiar para quem conhece Roblox;
- execução embutida e mais leve que recompilar Rust para cada ajuste de gameplay;
- possibilidade de sandbox e limites de instruções/memória;
- hot reload de scripts sem recompilar a engine.

A engine expõe uma API tipada e documentada ao Luau. Scripts não recebem acesso livre ao filesystem, rede, processos ou FFI. O agente pode escrever Rust quando estiver trabalhando na própria engine, mas isso exige compilação e validação; não será o fluxo normal para criar mecânicas de jogo.

## 5. Física e áudio

- Física MVP: colisão 2D simples e determinística implementada no projeto, suficiente para retângulos/círculos e consultas básicas.
- Física avançada posterior: avaliar rapier2d quando houver necessidade concreta de joints, colisões complexas e simulação robusta.
- Áudio: não incluir no primeiro marco. Na fase de áudio, avaliar kira para reprodução/mixagem em Rust, com backend abstraído.

## 6. Ponte MCP e IPC

- Protocolo MCP: SDK Rust `rmcp`, usando versão estável compatível com o protocolo adotado no momento da implementação.
- Transporte de cliente: stdio.
- Comunicação entre processo MCP e editor: IPC local com permissões do usuário (named pipe no Windows; socket Unix no Linux), sem porta TCP pública.
- Contratos: schemas JSON tipados, tools pequenas e específicas.
- Captura: imagem MCP em memória, com limites de dimensão e bytes.

O MCP não é uma “API para executar qualquer comando”. É uma superfície de ferramentas controlada sobre a API de domínio.

## 7. Como a IA programa o jogo

A IA é um colaborador de desenvolvimento, não um botão mágico nem um modelo embutido.

Fluxo esperado:
1. O agente lê `AGENTS.md`, capacidades da engine e estado do projeto.
2. Consulta cena, scripts, assets, erros e estrutura de arquivos via MCP.
3. Cria checkpoint.
4. Edita scripts Luau, receitas de assets e cenas por ferramentas tipadas.
5. Solicita validação estática/importação.
6. Executa o jogo no runtime.
7. Solicita screenshot da viewport/jogo.
8. Analisa a imagem e os diagnósticos, faz correções e repete.
9. Mostra resumo e diff para o usuário.

O usuário pode pedir uma mecânica inteira em linguagem natural, mas o agente precisa dividir o pedido em alterações verificáveis. Não aplicar mudanças destrutivas silenciosamente.

## 8. Facilidades para quem cria jogos

A engine deve automatizar tarefas repetitivas:
- templates de projeto e cenas iniciais;
- criar personagem com corpo, collider, câmera e script base;
- input actions nomeadas em vez de códigos de tecla espalhados;
- sistema de sinais/eventos para comunicação entre objetos;
- inspector que edita propriedades sem abrir código;
- drag-and-drop de assets para a cena;
- importação automática com presets;
- animações nomeadas e preview;
- TileMap e autotiling em marco posterior;
- templates de UI, botões, menus e HUD;
- mensagens de erro com botão para abrir arquivo/linha;
- Play/Stop rápido e reinício de cena;
- undo/redo consistente para ações humanas e do agente.

Essas facilidades devem ser ferramentas reais do editor/runtime, não apenas texto de documentação.

## 9. Riscos e validação

| Risco | Tratamento |
|---|---|
| wgpu não rodar em GPU muito antiga | teste de compatibilidade no hardware-alvo e backend isolado |
| editor egui parecer ferramenta técnica | tema, ícones, layout e interação próprios; testes de usabilidade |
| build demorar | medir clean/incremental, reduzir dependências e limitar features |
| scripts inseguros | sandbox Luau, limites de instruções/memória e API restrita |
| agente fazer alterações ruins | checkpoints, diff, validação, confirmação para destrutivo |
| geração de arte inconsistente | recipe determinística, preview, validação e revisão humana |

## 10. O que não escolher agora

- Tauri/Electron: adicionam WebView e não atendem à direção de UI nativa.
- Bevy como base completa: traz arquitetura de engine própria e aumenta o acoplamento; a Krust precisa de editor/protocolo próprios.
- recompilar Rust a cada mudança de gameplay: iteração lenta.
- IA/API paga obrigatória: o agente é externo e escolhido pelo usuário.
- formato binário proprietário prematuro: JSON versionado é melhor para inspeção, Git e agentes no início.
