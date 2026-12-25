# 05 — MCP local: ChatGPT e Claude

## Objetivo
A Krust fornece um servidor MCP local iniciado pelo cliente como processo filho. O transporte é JSON-RPC 2.0 por stdio, implementado pelo SDK oficial Rust `rmcp`. Não exige Codex, GitHub como ponte de execução nem uma API paga.

O cliente MCP inicia `krust-mcp.exe` e passa a raiz do projeto como argumento. As ferramentas MCP continuam somente de leitura até a conexão do processo MCP ao transporte IPC. Quando o editor é iniciado na raiz do projeto, ele também inicia um servidor IPC local para o estado vivo da cena.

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

As respostas são JSON em conteúdo textual MCP. O handshake, a negociação de protocolo e `tools/list` são gerenciados pelo SDK `rmcp`. As ferramentas de leitura não executam scripts nem compilam o projeto. As ferramentas `editor_*` controlam apenas a cena viva do editor por requests tipados; elas não gravam arquivos de cena nesta etapa. Diagnósticos atuais são verificações estruturais básicas, não substituem compilação ou validação completa.

## Contrato IPC (fundação M7)
A crate `krust-ipc` define envelopes JSON versionados, IDs de correlação, requests/responses tipados e framing newline-delimited. O contrato limita cada frame a 8 MiB e rejeita dimensões de captura nulas ou acima de 4096 px. O transporte Unix inicial usa socket local com permissões 0600, uma requisição por conexão, limite de leitura e correlação de resposta. Caminhos existentes que não sejam sockets são preservados. Um socket Unix só é removido na inicialização quando a conexão é recusada e a identidade do arquivo (device/inode) permanece igual após a verificação; o diretório `.krust` privado limita a corrida de substituição. O transporte Windows inicial usa named pipe síncrono, DACL protegida com acesso ao proprietário do objeto, LocalSystem e Administradores locais, além de rejeição de clientes remotos. O servidor processa uma requisição delimitada por conexão. A implementação dos transportes Unix e Windows passou pelos jobs correspondentes do CI #149. O editor agora inicia o servidor IPC em thread separada: socket `.krust/editor.sock` com diretório privado no Unix e named pipe local `krust-editor` no Windows. O handler encaminha cada pedido para a thread da UI por `EventLoopProxy`; a cena só é alterada na thread principal, usando `SceneHistory`. Nenhum listener TCP será aberto.

## Limites e segurança
- Somente stdio para MCP; nenhum listener TCP.
- A raiz é canonicalizada na inicialização.
- Caminhos absolutos, componentes `..` e caminhos que escapem da raiz são recusados.
- Symlinks são omitidos da árvore e da varredura de cenas; caminhos resolvidos precisam permanecer dentro da raiz.
- `krust.toml`: máximo de 1 MiB. Cada `.kscene`: máximo de 8 MiB.
- Árvore: profundidade máxima 8 e 1.000 entradas; diretórios `.git`, `.krust`, `target` e `build` são omitidos.
- Varredura de cenas: máximo de 1.000 arquivos e profundidade 8.
- Sem shell arbitrário ou execução de código.
- No Unix, o MCP exige `.krust` como diretório real com permissões privadas e `editor.sock` como socket; no Windows, usa o named pipe local `krust-editor`.
- `editor_get_status`, `editor_create_entity`, `editor_delete_entity`, `editor_set_entity_name`, `editor_set_entity_transform`, `editor_undo`, `editor_redo`, `editor_create_checkpoint`, `editor_restore_checkpoint`, `editor_capture_viewport`, `editor_play` e `editor_stop` encaminham requests tipados ao editor ativo.
- `editor_delete_entity` é destrutiva e só deve ser chamada após solicitação/confirmação do usuário.
- As alterações passam por `SceneHistory`, compartilhando Undo/Redo com a interface. Nenhuma dessas ferramentas salva automaticamente a cena em disco.

## Próximas etapas
A conexão `krust-mcp`→IPC e as ferramentas de status, mutação, undo/redo e Play/Stop estão implementadas no código. O CI #169 passou nos jobs Linux e Windows previstos. Os testes MCP cobrem metadados de capacidade, endpoint ausente e uma troca completa do cliente Unix com um servidor IPC simulado, verificando request ID e resposta de status. O servidor simulado não equivale a uma sessão com o editor real. Ainda falta validar editor↔MCP em execução e executar handshake/chamadas com clientes MCP reais (ChatGPT e Claude). `editor_create_checkpoint` e `editor_restore_checkpoint` operam sobre snapshots em memória. `editor_capture_viewport` lê o último frame da cena em um alvo offscreen, retorna pixels RGBA8 e reduz a saída para no máximo 512×512; a captura não inclui os painéis egui. Antes do primeiro frame, retorna erro explícito em vez de fabricar uma imagem. Testes CPU cobrem redução, preservação da proporção, bytes RGBA, ausência de upscale e rejeição de frames inconsistentes; eles não substituem a validação de readback em GPU real.
