# Krust Engine 2D

Engine 2D em Rust, nativa, leve e orientada a ferramentas para criação de jogos com suporte MCP local.

> Estado: base M0/M1 em andamento; pipeline de assets M2 implementado; renderer M3 com backend WGPU offscreen; runtime M4 inicial com loop fixo, input e sessão Play/Stop headless. A validação CI das alterações mais recentes e a execução em GPU real ainda estão pendentes. Consulte o roadmap para o estado exato.

## Comece por aqui

- [Visão e escopo](docs/00-visao-e-escopo.md)
- [Arquitetura](docs/01-arquitetura.md)
- [Decisões técnicas e stack](docs/09-decisoes-tecnicas.md)
- [Crates e responsabilidades](docs/02-crates.md)
- [Pipeline 2D](docs/03-pipeline-2d.md)
- [Projetos e assets](docs/04-formato-projeto.md)
- [Ponte MCP local](docs/05-mcp-local.md)
- [Contrato de geração de assets](docs/06-assets-ia.md)
- [Editor e UX](docs/07-editor.md)
- [Roadmap](docs/08-roadmap.md)
- [Guia para agentes](AGENTS.md)

## Direção técnica

- Workspace Rust com crates pequenas e dependências explícitas.
- UI nativa, sem Electron, Tauri ou WebView.
- Renderização 2D por backend substituível; o WGPU atual renderiza offscreen e ainda não apresenta em janela.
- Runtime headless com loop fixo, input abstrato e cópia descartável da cena para Play/Stop.
- MCP via `stdio` + JSON-RPC 2.0, com transporte local restrito ao projeto aberto.
- Projetos legíveis por Git, assets gerados por descrição declarativa e importados pela engine.
- Compilação incremental e perfil de desenvolvimento com foco em iteração rápida.

## Build

Requer Rust stable e Cargo.

```sh
cargo check --workspace
cargo test --workspace
```

O executável do editor e o servidor MCP serão adicionados ao workspace conforme os marcos do roadmap.
