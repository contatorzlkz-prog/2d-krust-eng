# 05 — MCP local: ChatGPT e Claude

## Objetivo
A Krust fornece um servidor MCP local iniciado pelo cliente como processo filho. O transporte é JSON-RPC 2.0 por stdio, implementado pelo SDK oficial Rust `rmcp`. Não exige Codex, GitHub como ponte de execução nem uma API paga.

O cliente MCP inicia `krust-mcp.exe` e passa a raiz do projeto como argumento. O servidor mantém acesso somente de leitura nesta primeira etapa. A integração com o estado vivo do editor por IPC fica para um marco posterior.

## Inicialização
Exemplo de configuração ilustrativo para um cliente compatível:
```json
{
  "mcpServers": {
    "krust": {
      "command": "C:\\Krust\\bin\\krust-mcp.exe",
      "args": ["C:\\Games\\MeuJogo"]
    }
  }
}
```

O diretório informado deve conter `krust.toml`. Se nenhum argumento for passado, o processo usa o diretório de trabalho atual. Cada cliente mantém suas próprias credenciais; não colocar tokens ou chaves no projeto.

## Tools implementadas (M6 — leitura)
- `project_get_info`: nome, versão, manifest e quantidade de cenas.
- `project_tree`: lista arquivos e diretórios com profundidade e quantidade máximas configuráveis.
- `scene_inspect`: lê um arquivo `.kscene` versionado e retorna IDs, nomes e transforms das entidades.
- `read_diagnostics`: verifica o TOML do manifest e a estrutura/serialização das cenas.

As respostas são JSON em conteúdo textual MCP. O handshake, a negociação de protocolo e `tools/list` são gerenciados pelo SDK `rmcp`. O servidor não executa scripts, não compila, não inicia o jogo e não altera arquivos. Diagnósticos atuais são verificações estruturais básicas, não substituem compilação ou validação completa.

## Limites e segurança
- Somente stdio; nenhum listener TCP.
- A raiz é canonicalizada na inicialização.
- Caminhos absolutos, componentes `..` e caminhos que escapem da raiz são recusados.
- Symlinks são omitidos da árvore e da varredura de cenas; caminhos resolvidos precisam permanecer dentro da raiz.
- `krust.toml`: máximo de 1 MiB. Cada `.kscene`: máximo de 8 MiB.
- Árvore: profundidade máxima 8 e 1.000 entradas; diretórios `.git`, `.krust`, `target` e `build` são omitidos.
- Varredura de cenas: máximo de 1.000 arquivos e profundidade 8.
- Sem shell arbitrário, execução de código ou ferramentas de escrita.

## Próximas etapas
M7 adicionará integração com o editor por IPC local protegido, checkpoints e operações tipadas de escrita/execução/captura. Ferramentas de assets e captura visual não fazem parte do M6 atual.
