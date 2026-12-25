# 01 — Arquitetura

## Princípio
Crates pequenas com dependências unidirecionais. O núcleo não conhece janela, GPU, editor ou MCP. UI e agentes usam os mesmos comandos de domínio.

## Camadas
```text
 ChatGPT / Claude / MCP client
            |
      JSON-RPC stdio
            |
         krust-mcp
            |
     IPC local protegido
            |
       krust-editor
      /     |       \
  krust-ui viewport project
      \     |       /
       krust-runtime
            |
  krust-render + krust-assets
            |
         krust-core
            |
         krust-math
```
O diagrama é conceitual; crates não implementadas podem ainda não existir no workspace.

## Dependências
- krust-math: vetores, retângulos, matrizes e transforms 2D.
- krust-core: IDs, cena, componentes, comandos, undo, schema e diagnóstico; depende de math.
- krust-assets: receitas, importação, atlas e conversão.
- krust-render: renderer, batching, câmera e captura.
- krust-runtime: execução sem editor, input e Play/Stop.
- krust-ui: widgets, layout e tema; não conhece MCP.
- krust-editor: composição da aplicação e painéis.
- krust-mcp: protocolo e tradução para APIs do editor/runtime.
- krust-cli (futuro): validate, run, build e package.

## Mutação única
MCP request → comando tipado → validação → CommandBus → estado → evento → UI/runtime.
Agentes nunca alteram memória interna diretamente.

## Unsafe
Núcleo, formatos, validadores e servidor MCP permanecem Rust seguro. Unsafe gráfico fica isolado em adaptadores pequenos com invariantes documentadas.
