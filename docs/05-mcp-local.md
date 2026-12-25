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

## Contrato IPC (fundação M7)
A crate `krust-ipc` define envelopes JSON versionados, IDs de correlação, requests/responses tipados e framing newline-delimited. O contrato limita cada frame a 1 MiB e rejeita dimensões de captura nulas ou acima de 4096 px. O transporte Unix inicial usa socket local com permissões 0600, uma requisição por conexão, limite de leitura e correlação de resposta. Caminhos já existentes nunca são removidos automaticamente. O transporte Windows inicial usa named pipe síncrono, DACL protegida com acesso ao proprietário do objeto, LocalSystem e Administradores locais, além de rejeição de clientes remotos. O servidor processa uma requisição delimitada por conexão. A implementação ainda precisa passar pela validação CI Windows e por teste ponta a ponta com o processo MCP/editor; não considerar a ponte integrada. Nenhum listener TCP será aberto.

## Limites e segurança
- Somente stdio para MCP; nenhum listener TCP.
- A raiz é canonicalizada na inicialização.
- Caminhos absolutos, componentes `..` e caminhos que escapem da raiz são recusados.
- Symlinks são omitidos da árvore e da varredura de cenas; caminhos resolvidos precisam permanecer dentro da raiz.
- `krust.toml`: máximo de 1 MiB. Cada `.kscene`: máximo de 8 MiB.
- Árvore: profundidade máxima 8 e 1.000 entradas; diretórios `.git`, `.krust`, `target` e `build` são omitidos.
- Varredura de cenas: máximo de 1.000 arquivos e profundidade 8.
- Sem shell arbitrário, execução de código ou ferramentas de escrita no servidor MCP atual.

## Próximas etapas
M7 ainda precisa do named pipe Windows com ACL explícita, integração do socket/pipe ao processo MCP e ao editor, checkpoints, operações tipadas efetivas de escrita/execução/captura e testes ponta a ponta. O transporte Unix atual é apenas a camada de conexão e framing; não altera cenas por conta própria.
