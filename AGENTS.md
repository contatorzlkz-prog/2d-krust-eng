# AGENTS.md — Krust Engine 2D

Fonte única de verdade para ChatGPT, Claude e agentes que editam este repositório.

## Identidade
Krust 2D é uma engine 2D nativa escrita prioritariamente em Rust. A experiência combina viewport, cenas e inspector de uma engine como Godot com uma hierarquia de objetos clara como Roblox Studio. Agentes externos conectam-se por MCP local; a engine não depende do Codex.

## Regras obrigatórias
1. Leia o documento específico da tarefa antes de alterar arquivos.
2. Faça mudanças pequenas e localizadas. Não reestruture crates fora do escopo.
3. Não diga que compila, funciona ou foi testado sem executar a validação. Sem terminal, marque NÃO TESTADO.
4. Não invente APIs, structs ou versões de crates; confira os arquivos atuais.
5. Evite dependências pesadas. Prefira std e crates pequenas, justificadas e compatíveis.
6. Não use Electron, Tauri, WebView, HTML ou CSS na interface principal.
7. Não inclua chaves, tokens, credenciais ou dados privados no repositório.
8. MCP usa stdio e IPC local protegido por padrão; nunca abra listener TCP público.
9. Toda alteração da cena passa por API de domínio comum, validação, undo e diagnóstico.
10. Toda operação de arquivo fica confinada à raiz do projeto ativo. Rejeite traversal, caminhos absolutos não autorizados e symlinks que escapem da raiz.
11. Não execute código arbitrário gerado por IA. Prefira receitas declarativas validadas e sandbox.
12. Prefira captura em RAM com limites de tamanho; não crie temporários sem necessidade.
13. Krust 2D é independente da Krust 3D. Reutilize somente código existente após avaliar licença, dependências, compatibilidade e testes.
14. Use Rust seguro. Unsafe exige justificativa e invariantes documentadas.
15. Não adicione recursos fora do marco atual.

## Fluxo antes de editar
- Identifique o marco do roadmap.
- Liste até 5 arquivos que serão tocados e por quê.
- Leia os módulos e contratos envolvidos.
- Faça a menor alteração suficiente.
- Rode cargo fmt --check, cargo check --workspace e testes relevantes quando houver terminal.
- Informe comandos realmente executados e resultados.
- Alterações de arquitetura/API terminam com HANDOFF de até 4 linhas.

## Estilo Rust
- Rust edition 2021 inicialmente.
- Tipos pequenos, nomes claros e erros explícitos com Result.
- Evite unwrap em caminhos de execução.
- Formatos persistidos e contratos JSON precisam de versão.
- Sem abstrações prematuras ou dependências circulares.

## Instruções para agentes
ChatGPT: documentação, boilerplate pequeno, testes unitários e tarefas delimitadas.
Claude: revisão técnica, lifetimes/borrow checker, backend gráfico, IPC/MCP e arquitetura crítica.
Qualquer agente MCP: comece por project_get_info e project_tree/scene_inspect; crie checkpoint antes de lotes de mutações; valide e capture a viewport depois de mudanças visuais. Não faça operações destrutivas sem confirmação humana.

## Stack padrão
Consulte `docs/09-decisoes-tecnicas.md` antes de escolher dependências. Não substitua as tecnologias definidas sem ADR. A IA programa gameplay principalmente em Luau por meio da API sandbox da engine; Rust é usado para o motor e ferramentas nativas.

## Estado real
Documentação descreve intenção. Só trate uma função como implementada quando houver código, teste e integração no editor/runtime. Consulte docs/08-roadmap.md.
