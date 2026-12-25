# 05 — MCP local: ChatGPT e Claude

## Objetivo
A engine fornece um servidor MCP local que clientes compatíveis iniciam como processo filho. Transporte recomendado: JSON-RPC 2.0 por stdio. Isso permite integrar clientes ChatGPT que aceitem servidores MCP e Claude Desktop/Code; não exige Codex e não usa GitHub como ponte de execução.

A conexão exata depende das capacidades e configurações de cada cliente. O projeto fornece krust-mcp.exe e exemplos de configuração JSON separados por cliente/versão.

## Fluxo
```text
ChatGPT / Claude
      | MCP stdio
   krust-mcp.exe
      | IPC local protegido
  Editor / Runtime
      |
  Projeto aberto
```
Sem editor, MCP pode validar e inspecionar em headless. Captura visual exige backend ativo.

## Exemplo ilustrativo
O schema exato varia por cliente:
```json
{
  "mcpServers": {
    "krust": {
      "command": "C:\\Krust\\bin\\krust-mcp.exe",
      "args": [],
      "env": {}
    }
  }
}
```
Não inserir credenciais de ChatGPT/Claude nem chaves de API. Cada cliente mantém suas próprias credenciais.

## Tools planejadas
Leitura:
- project_get_info
- project_tree
- scene_inspect
- asset_inspect
- read_diagnostics
- capture_viewport

Mutação:
- checkpoint_create / checkpoint_undo
- scene_create_node / scene_update_node / scene_delete_node / scene_reparent_node
- asset_create_recipe / asset_import / asset_update_settings
- script_write (não executar automaticamente)
- project_run / project_stop / project_validate

Tools mutáveis validam schema e retornam resultado/diff. Operações destrutivas exigem confirmação ou são recusadas sem confirmação explícita.

## Segurança
- stdio por padrão; sem TCP público.
- IPC com ACL do usuário no Windows e permissões restritas no Unix.
- Confinar operações ao projeto aberto.
- Limites de tamanho, dimensões, número de nós e duração.
- Rejeitar traversal e caminhos fora da raiz.
- Não executar shell arbitrário recebido por MCP.
- Separar leitura e escrita.

## Captura
capture_viewport retorna conteúdo de imagem MCP quando o cliente suporta. Captura em RAM, dimensões limitadas, sem temporário em disco. O agente inspeciona estado lógico, captura quando necessário, analisa e ajusta.
