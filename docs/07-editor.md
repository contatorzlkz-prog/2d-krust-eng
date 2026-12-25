# 07 — Editor e experiência visual

## Layout
```text
┌────────────────────────────────────────────────────────────────┐
│ Projeto  Cena  Jogo  Assets                         Play Pause Stop│
├──────────────┬───────────────────────────────────┬───────────────┤
│ Hierarquia   │                                   │ Inspetor      │
│ Cena         │             Viewport 2D           │ Propriedades  │
│              │                                   │               │
├──────────────┤                                   ├───────────────┤
│ Arquivos     │                                   │ Assets        │
│ Scripts      │                                   │               │
├──────────────┴───────────────────────────────────┴───────────────┤
│ Diagnósticos / Importação / Build / Saída                        │
└────────────────────────────────────────────────────────────────┘
```

## Navegação
- Hierarquia com expand/collapse, busca, drag-and-drop e menu de contexto.
- Arquivos mostra estrutura real sem cache/temp.
- Inspector baseado em schemas de componentes.
- Viewport com pan, zoom, seleção, gizmos e snap.
- Painel inferior recolhível para erros, import, validação e saída.

## Identidade
Tema escuro sóbrio, superfícies contrastantes, acento azul/ciano moderado, ícones vetoriais consistentes, tipografia legível e painéis redimensionáveis. Evitar neon, glow, glassmorphism, cards gigantes e visual de dashboard web.

## Interação
Play/Stop usa runtime separado do estado de edição. Undo/Redo cobre estrutura e propriedades. Mudanças MCP têm indicação discreta de origem. Idle sem redesenho contínuo quando o backend suportar eventos. Atalhos serão documentados depois.

## Incremental
Primeiro viewport e hierarchy. Depois inspector, assets e painéis auxiliares. Não copiar toda a superfície de Godot ou Roblox na primeira versão.

## Estado de implementação (M5)\nO crate `krust-editor` cria uma janela nativa com `winit` 0.29 e apresenta o frame por uma surface WGPU. `egui-winit` encaminha eventos e `egui-wgpu` desenha a interface no mesmo device/queue. `egui_dock` mantém Viewport 2D, Hierarchy e Inspector reorganizáveis.\n\nO documento do editor contém uma cena editável real, seleção por Hierarchy e clique no viewport, criação/exclusão de nós e edição de nome e Transform (posição, rotação e escala). O viewport usa o renderer WGPU e a câmera 2D; pan com botão do meio e zoom pela roda do mouse. Enquanto os assets não estiverem integrados, os nós usam sprites sólidos coloridos pela textura branca de fallback.\n\nPlay cria uma cópia isolada da cena no `RuntimeSession`; Stop descarta as mutações de runtime. O loop usa passo fixo do runtime, atualiza o primeiro nó com WASD/setas e limita a frequência de redraw em execução. A cena de edição permanece separada.\n\nLimitações restantes: não há ainda importação de assets no editor, gizmos de transformação, undo/redo, persistência/abertura de projeto ou validação visual em GPU real. A seleção e o inspector operam sobre o modelo de cena atual, sem sistema genérico de componentes.