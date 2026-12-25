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

## Estado de plataforma (M5)
O crate `krust-editor` cria uma janela nativa com `winit` 0.29, mantém a janela em `Arc` para a lifetime da surface e cria a surface com a mesma instância WGPU usada pelo renderer. O editor inicializa `WgpuRenderer::new_for_surface`, encaminha eventos de janela para `egui-winit` e renderiza a interface com `egui-wgpu` na mesma surface e no mesmo device/queue do renderer.

A janela já apresenta um frame limpo com fundo escuro via WGPU. A surface é redimensionada no próximo frame; eventos Lost/Outdated provocam reconfiguração. Ainda não há cena carregada, viewport interativo, egui, hierarchy, inspector ou docking. O renderer de surface não oferece captura direta; o backend offscreen mantém essa função.
