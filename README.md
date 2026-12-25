# Krust Engine 2D

Engine 2D em Rust, nativa, leve e orientada a ferramentas para criação de jogos com suporte MCP local.

> Estado: fundação do projeto. Recursos descritos na documentação são contratos e roadmap; não significam que já estejam implementados.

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
- Renderização 2D com backend inicial simples; compatibilidade legada será validada antes de prometer suporte.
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
