# 00 — Visão e escopo

## O que é a Krust 2D
A Krust 2D é uma engine para criação de jogos 2D, escrita em Rust, com editor nativo e integração local com agentes de IA por MCP. O usuário deve conseguir criar cenas, personagens, animações, interfaces e lógica de jogo sem precisar conhecer os formatos internos dos assets.

A experiência combina:
- Godot: editor integrado, viewport, inspector, cenas e recursos.
- Roblox Studio: hierarquia clara de objetos e organização do projeto.
- Rust: núcleo modular, segurança de memória e compilação incremental.
- Agentes externos: ChatGPT compatível com MCP e Claude conectam-se como clientes independentes, sem depender do Codex.

Krust 2D é independente da Krust 3D existente. O projeto 3D serve como referência e possível fonte de componentes reutilizáveis, não como dependência automática.

## Pilares
1. Editor 2D utilizável: viewport, hierarquia, inspector, arquivos, assets, diagnóstico e Play/Stop.
2. Rust-first: engine, runtime, formatos e ferramentas em Rust.
3. MCP local: agentes inspecionam, editam, executam e recebem capturas.
4. Assets por intenção: agente cria receita declarativa; a engine valida, converte e importa.
5. Iteração rápida: dependências mínimas e crates pequenas para limitar recompilações.

## Plataforma
Primeiro alvo: Windows desktop, sem impedir Linux no futuro. Hardware modesto é um objetivo a medir, não uma promessa antes de benchmarks. UI principal sem WebView.

## MVP
- Workspace Rust organizado e CI.
- Formato de projeto versionável.
- Cena 2D com entidades, Transform2D, SpriteRenderer e Camera2D.
- Renderizador 2D e backend inicial.
- Editor nativo com viewport e hierarquia.
- Runtime Play/Stop.
- Importação de textura e atlas básico.
- Servidor MCP stdio com leitura e mutação controlada.
- Captura de viewport para MCP.
- Templates e documentação de agentes.

## Fases posteriores
Spritesheet/timeline; esqueleto 2D; tilesets; física; UI in-game; áudio; exportação standalone; geração assistida de personagens/texturas.

Fora do MVP: IA hospedada dentro da engine, treino de modelos, cloud obrigatório, multiplayer, editor 3D e compatibilidade total com outras engines.

## Fluxo de criação com IA
1. Usuário pede um personagem (ex.: esqueleto pixel art, frames 64×64, idle e caminhada).
2. Agente consulta o projeto e as capacidades MCP.
3. Agente produz uma receita tipada com dimensões, paleta, pivô e animações.
4. Engine valida limites, transparência, nomes e referências.
5. Pipeline converte receita/código de desenho restrito para bitmap e asset interno.
6. Editor exibe preview e diagnósticos.
7. Agente executa a cena, lê erros e solicita captura da viewport.
8. Usuário revisa e solicita ajustes.

A engine não deve prometer arte de qualidade gerada magicamente. Ela automatiza conversão, validação e integração dos assets.

## Definição de pronto
Uma função só é considerada pronta quando tem contrato, código compilável, testes, integração real no fluxo e tratamento de erros. Desempenho deve ser medido.
