# 02 — Crates e responsabilidades

| Crate | Responsabilidade |
|---|---|
| krust-math | Vec2, Rect, Mat3/transform 2D, cores |
| krust-core | IDs, entidades, componentes, cenas, comandos, undo |
| krust-assets | texturas, fontes, atlas, spritesheets, recipes e importadores |
| krust-render | renderer 2D, batches, câmera, backend e captura |
| krust-physics | colisão 2D e consultas espaciais |
| krust-script | API de scripting, sandbox e hot reload (posterior) |
| krust-runtime | loop do jogo, input e Play/Stop |
| krust-ui | widgets e layout nativos |
| krust-editor | launcher, viewport, explorer, inspector e painéis |
| krust-mcp | servidor MCP stdio e IPC local |
| krust-cli | validar, executar e empacotar (futuro) |

## Política
O núcleo deve compilar sem SDK gráfico. Backend deve ser substituível. MCP não conhece structs privadas da UI. Geração/importação de imagem deve ser offline e testável. Novos crates precisam de objetivo, dependências e critérios de conclusão.

## Reuso da Krust 3D
Candidatos a auditoria:
- regras de workspace e agentes;
- IDs estáveis, CommandBus, undo/checkpoints e diagnósticos;
- VFS confinada e formatos de projeto;
- arquitetura MCP stdio + IPC;
- launcher e componentes de UI sem dependência de viewport 3D;
- operações matemáticas simples, adaptadas para 2D.

Não copiar automaticamente:
- backend D3D11/OpenGL e shaders 3D;
- malhas, câmera 3D, quatérnios e física 3D;
- contratos que assumem World/Lighting/Players;
- stubs e recursos apenas documentados.

Copiar código somente após verificar existência, licença, dependências, compatibilidade e testes. Reescrever uma pequena parte pode custar menos que importar complexidade 3D.
