//! Dockable editor workspace layout and initial panel contents.

use egui::{Id, Ui, WidgetText};
use egui_dock::{DockArea, DockState, NodeIndex, Style, TabViewer};

/// Panels available in the initial editor workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorTab {
    Viewport,
    Hierarchy,
    Inspector,
}

impl EditorTab {
    fn title(self) -> &'static str {
        match self {
            Self::Viewport => "Viewport 2D",
            Self::Hierarchy => "Hierarchy",
            Self::Inspector => "Inspector",
        }
    }
}

/// Owns the user's dockable editor workspace.
pub struct EditorLayout {
    dock_state: DockState<EditorTab>,
}

impl Default for EditorLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorLayout {
    /// Creates the initial layout: hierarchy on the left, inspector on the right,
    /// and the viewport in the center.
    pub fn new() -> Self {
        let mut dock_state = DockState::new(vec![EditorTab::Viewport]);
        let surface = dock_state.main_surface_mut();
        surface.split_left(NodeIndex::root(), 0.20, vec![EditorTab::Hierarchy]);
        surface.split_right(NodeIndex::root(), 0.23, vec![EditorTab::Inspector]);

        Self { dock_state }
    }

    /// Draws the dock area inside an egui UI.
    pub fn show(&mut self, ui: &mut Ui) {
        let style = Style::from_egui(ui.style().as_ref());
        DockArea::new(&mut self.dock_state)
            .style(style)
            .show_inside(ui, &mut EditorTabViewer);
    }

    /// Returns the number of tabs currently present, including moved tabs.
    pub fn tab_count(&self) -> usize {
        self.dock_state.iter_all_tabs().count()
    }
}

struct EditorTabViewer;

impl TabViewer for EditorTabViewer {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::new(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            EditorTab::Viewport => {
                ui.centered_and_justified(|ui| {
                    ui.label("Viewport 2D — cena ainda não carregada");
                });
            }
            EditorTab::Hierarchy => {
                ui.heading("Cena");
                ui.separator();
                ui.label("Nenhum objeto na cena.");
            }
            EditorTab::Inspector => {
                ui.heading("Propriedades");
                ui.separator();
                ui.label("Selecione um objeto para inspecionar.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_layout_contains_the_three_primary_panels() {
        let layout = EditorLayout::new();
        assert_eq!(layout.tab_count(), 3);
    }
}
