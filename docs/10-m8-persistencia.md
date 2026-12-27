# 10 — M8: persistência de projeto e cenas

## Objetivo

Transformar o editor atual, que mantém a cena apenas em memória, em um fluxo utilizável de projeto: abrir um projeto existente, criar um projeto mínimo, abrir/salvar cenas e indicar alterações não salvas. A persistência deve funcionar da mesma forma para edições feitas pela interface e por ferramentas MCP.

M8 não é o marco de importação de assets, scripting Luau, build/exportação ou novos componentes de cena.

## Estado de partida verificado

- `Scene` possui JSON versionado (`schema_version`) e serialização `to_json`/`from_json`.
- A crate compartilhada `krust-project` implementa o manifest TOML tipado/versionado, criação e abertura de projetos, resolução confinada de caminhos e persistência de cenas.
- O editor inicia em uma tela de criação/abertura por caminho; não assume o diretório de trabalho como projeto.
- `EditorDocument` mantém raiz/caminho do projeto, cena atual, histórico, runtime, checkpoints e revisões dirty/saved.

## Progresso de implementação

- Projeto: criação mínima sem sobrescrever diretórios existentes; abertura valida manifest e cena inicial antes de substituir o documento.
- Persistência: leitura e gravação de `.kscene` com limite de 8 MiB, rejeição de traversal/absolutos/symlinks e substituição atômica (rename Unix; `MoveFileExW` com replace/write-through no Windows).
- Editor: tela inicial, Save, Save As com confirmação explícita de sobrescrita, abertura de cenas secundárias por caminho relativo e troca de projeto/cena com opções salvar, descartar ou cancelar.
- Estado: mutações UI/MCP, Undo/Redo e restore de checkpoint marcam dirty; salvar atualiza a revisão salva; Play/Stop não marca a cena de edição como alterada. Escape também respeita a confirmação de fechamento.
- IPC/MCP: `editor_save_scene` salva somente no caminho associado ao documento; `editor_get_status` informa dirty e caminho da cena.
- Testes: round-trip, caminhos inválidos, symlinks, salvamento por IPC, Save As, abertura de cena e estado dirty. O CI #252 passou no Linux (formatação, check, testes e Clippy do workspace) e Windows (formatação, check, testes e Clippy de `krust-ipc`/`krust-project`).
- Pendente: validação manual dos fluxos completos na interface Windows. O CI Windows não compila nem executa a janela gráfica do editor; nenhuma validação GPU real foi feita.

## Entregas

### 1. Modelo de projeto

Criar uma API pequena e testável para abrir e validar um projeto existente a partir de `krust.toml`.

- Manifest TOML tipado e versionado, com nome do projeto, versão do formato e caminho relativo da cena inicial.
- Valores padrão explícitos para campos opcionais; rejeitar versões de formato desconhecidas.
- Resolver a raiz por canonicalização e manter caminhos de cena relativos à raiz.
- Rejeitar caminhos absolutos, componentes `..`, symlinks e destinos que escapem da raiz.
- Não criar um projeto automaticamente quando o diretório informado não contém um manifest válido.

### 2. Criar e abrir projeto

- Aceitar o caminho do projeto como argumento de inicialização do editor; sem argumento, mostrar uma tela inicial em vez de assumir silenciosamente que o diretório atual é um projeto.
- Criar projeto em diretório escolhido, com estrutura mínima (`krust.toml` e `scenes/`) e uma cena inicial válida.
- Não sobrescrever arquivos existentes durante criação. Se o destino já contiver arquivos, abortar com diagnóstico claro.
- Abertura valida manifest e cena inicial antes de substituir o documento atualmente aberto.

### 3. Persistência de cenas

- Salvar e carregar `.kscene` usando o formato JSON versionado já existente.
- Salvar primeiro em arquivo temporário no mesmo diretório, validar o conteúdo e só então substituir o destino; limpar temporários em falhas.
- Limitar leitura e escrita a 8 MiB por cena nesta versão.
- Não seguir symlinks e não permitir que caminhos de cena escapem da raiz.
- Erros de permissão, arquivo inválido, versão desconhecida, diretório inexistente e falha de substituição devem ser apresentados sem encerrar o editor.
- `Save` salva no caminho atual; `Save As` exige caminho novo e confirmação explícita quando o destino já existe.

### 4. Estado de edição e interface

- O documento mantém caminho da raiz, caminho da cena atual, revisão atual e revisão salva.
- Qualquer mutação bem-sucedida — UI, undo/redo, checkpoint restore ou MCP — atualiza a revisão do documento.
- Após salvar com sucesso, a revisão salva passa a corresponder à revisão gravada. Documento novo ou alterado fica dirty.
- Mostrar indicador discreto de alteração não salva no título/toolbar.
- Antes de abrir outro projeto/cena ou fechar, oferecer salvar, descartar ou cancelar. Cancelar mantém o documento atual intacto.
- Play/Stop não deve marcar a cena de edição como alterada quando apenas a cópia isolada do runtime muda.

### 5. Integração MCP/IPC

- Adicionar `editor_save_scene` para salvar a cena atualmente aberta no caminho já associado ao documento; a ferramenta não recebe caminho arbitrário.
- `editor_get_status` passa a informar se o documento está dirty e se existe caminho de salvamento.
- A operação de salvar não altera a cena nem limpa o histórico Undo/Redo.
- Não adicionar abertura de projeto/cena ou descarte de alterações via MCP neste marco. Essas operações podem descartar trabalho humano e ficam restritas à interface com confirmação.
- A gravação MCP usa exatamente a mesma rotina de persistência e as mesmas validações da interface.

## Fora do escopo

- Navegador de arquivos completo, painel Assets e importação de texturas.
- Arrastar assets para viewport, atlas editor e recipes UI.
- Autosave, recuperação de crash, backups/versionamento e sincronização em nuvem.
- Alterações no schema da cena, componentes novos ou migração automática de versões antigas.
- Persistir layout de painéis, câmera, seleção, preferências ou checkpoints.
- Abrir/salvar scripts Luau ou executar código gerado.
- Exportação/build de jogos.

## Segurança e integridade

- Toda operação recebe caminhos relativos ao projeto, exceto a escolha inicial da raiz.
- Canonicalizar a raiz uma vez; validar cada componente e destino. Rejeitar symlinks, traversal e caminhos absolutos fornecidos como caminhos internos.
- Não usar `create_dir_all` em caminhos arbitrários antes de validar a contenção.
- Escrita atômica deve usar temporário exclusivo no mesmo diretório e uma estratégia de substituição compatível com Windows e Unix. Não remover o arquivo original antes de confirmar que a substituição pode ser concluída.
- Limites de tamanho são aplicados antes de alocar/ler conteúdo. Nenhum segredo ou preferência local é gravado no manifest.
- Abrir uma cena só substitui o documento atual depois que manifest, caminho, bytes e schema foram validados.

## Arquivos e áreas prováveis

A implementação deve começar com mudanças localizadas, em até cinco arquivos por etapa:
- Nova crate `krust-project` para manifest, resolução confinada de caminhos e operações de projeto/cena, caso a revisão de dependências confirme que isso evita duplicação entre editor e MCP.
- `crates/krust-editor/src/layout.rs` e `src/lib.rs` para estado do documento, ações de UI e ciclo de vida.
- `crates/krust-ipc/src/lib.rs` e `crates/krust-mcp/src/main.rs` para status e `editor_save_scene`.
- `Cargo.toml` raiz e documentação somente quando necessários para registrar a nova crate e contrato.

Não implementar tudo em um único commit. Primeiro fechar e testar a API de projeto/persistência; depois integrar editor; por último expor save pelo MCP.

## Critérios de conclusão

1. Testes unitários cobrem manifest válido/inválido, versão desconhecida, caminhos absolutos, traversal, symlinks, limites de tamanho e caminhos fora da raiz.
2. Testes de persistência cobrem round-trip de cena, arquivo corrompido, falha de escrita e substituição segura sem perda do arquivo anterior.
3. Testes do documento cobrem dirty/saved revision em mutação, undo/redo, save, checkpoint restore e Play/Stop.
4. Testes IPC/MCP comprovam que `editor_save_scene` salva o documento associado e não aceita caminho arbitrário.
5. Editor inicia com projeto válido, cria projeto, abre cena, salva e lida com cancelar/descartar sem perder alterações.
6. CI Linux e Windows passa em formatação, check, testes e Clippy.
7. Validação manual no Windows confirma os fluxos de criação/abertura/salvamento. GPU real não é critério de M8, pois persistência não depende da renderização.

## Ordem de execução

1. Revisar APIs de filesystem e estratégia de substituição atômica para Windows/Unix; definir o manifest tipado e seus testes.
2. Implementar crate/API de projeto e persistência com testes isolados.
3. Integrar raiz/cena/revisões ao `EditorDocument` e conectar os comandos da interface.
4. Adicionar status e salvamento MCP via IPC, sem permitir abertura/descarte remoto.
5. Atualizar documentação, rodar CI e registrar explicitamente o que ainda exige teste manual.
