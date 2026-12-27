//! Dockable editor workspace with live scene hierarchy and inspector.

use std::{collections::VecDeque, path::PathBuf};

use egui::{Id, Sense, Ui, WidgetText};
use egui_dock::{DockArea, DockState, NodeIndex, Style, TabViewer};
use krust_core::{EntityId, Scene, SceneCommand, SceneHistory};
use krust_math::{Rect, Vec2};
use krust_project::ProjectRoot;
use krust_render::Color;
use krust_runtime::RuntimeSession;
use krust_runtime::SpriteBinding;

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

/// Mutable document state shared by the editor panels and runtime.
pub(super) struct EditorCheckpoint {
    id: String,
    scene: Scene,
    history: SceneHistory,
    selected: Option<EntityId>,
}

pub struct EditorDocument {
    pub scene: Scene,
    pub runtime: RuntimeSession,
    pub history: SceneHistory,
    pub selected: Option<EntityId>,
    pub camera_position: Vec2,
    pub camera_zoom: f32,
    pub viewport_rect: Option<egui::Rect>,
    pub(super) checkpoints: VecDeque<EditorCheckpoint>,
    pub(super) next_checkpoint_id: u64,
    pub project: Option<ProjectRoot>,
    pub scene_path: Option<PathBuf>,
    pub(super) revision: u64,
    pub(super) saved_revision: u64,
    pub project_path_input: String,
    pub project_name_input: String,
    pub project_error: Option<String>,
    pub save_as_path: String,
    pub open_scene_path: String,
    pub(super) project_switch_confirmation: bool,
    pub(super) pending_project_path: Option<PathBuf>,
    pub(super) overwrite_confirmation: bool,
    pub(super) pending_save_as_path: Option<PathBuf>,
    pub(super) scene_switch_confirmation: bool,
    pub(super) pending_scene_path: Option<PathBuf>,
    pub(super) close_confirmation: bool,
    pub(super) should_close: bool,
}

impl Default for EditorDocument {
    fn default() -> Self {
        let mut scene = Scene::new();
        let selected = Some(scene.create_entity("Sprite"));
        Self {
            scene,
            runtime: RuntimeSession::default(),
            history: SceneHistory::default(),
            selected,
            camera_position: Vec2::ZERO,
            camera_zoom: 1.0,
            viewport_rect: None,
            checkpoints: VecDeque::new(),
            next_checkpoint_id: 1,
            project: None,
            scene_path: None,
            revision: 0,
            saved_revision: 0,
            project_path_input: String::new(),
            project_name_input: "My Game".to_owned(),
            project_error: None,
            save_as_path: "scenes/level.kscene".to_owned(),
            open_scene_path: "scenes/main.kscene".to_owned(),
            project_switch_confirmation: false,
            pending_project_path: None,
            overwrite_confirmation: false,
            pending_save_as_path: None,
            scene_switch_confirmation: false,
            pending_scene_path: None,
            close_confirmation: false,
            should_close: false,
        }
    }
}

impl EditorDocument {
    pub fn open_project(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let project = ProjectRoot::open(path).map_err(|error| error.to_string())?;
        let scene_path = project.manifest().project.start_scene.clone();
        let scene = project
            .load_scene(&scene_path)
            .map_err(|error| error.to_string())?;
        let selected = scene.entities().next().map(|entity| entity.id);
        Ok(Self {
            scene,
            runtime: RuntimeSession::default(),
            history: SceneHistory::default(),
            selected,
            camera_position: Vec2::ZERO,
            camera_zoom: 1.0,
            viewport_rect: None,
            checkpoints: VecDeque::new(),
            next_checkpoint_id: 1,
            project: Some(project),
            scene_path: Some(scene_path),
            revision: 1,
            saved_revision: 1,
            project_path_input: String::new(),
            project_name_input: "My Game".to_owned(),
            project_error: None,
            save_as_path: "scenes/level.kscene".to_owned(),
            open_scene_path: "scenes/main.kscene".to_owned(),
            project_switch_confirmation: false,
            pending_project_path: None,
            overwrite_confirmation: false,
            pending_save_as_path: None,
            scene_switch_confirmation: false,
            pending_scene_path: None,
            close_confirmation: false,
            should_close: false,
        })
    }

    pub fn create_project(
        path: impl AsRef<std::path::Path>,
        name: impl Into<String>,
    ) -> Result<Self, String> {
        ProjectRoot::create(&path, name).map_err(|error| error.to_string())?;
        Self::open_project(path)
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn save_scene(&mut self) -> Result<(), String> {
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| "no project is open".to_owned())?;
        let scene_path = self
            .scene_path
            .as_ref()
            .ok_or_else(|| "no scene save path is associated".to_owned())?;
        project
            .save_scene(scene_path, &self.scene)
            .map_err(|error| error.to_string())?;
        self.saved_revision = self.revision;
        Ok(())
    }

    pub fn save_scene_as(&mut self, relative: impl AsRef<std::path::Path>) -> Result<(), String> {
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| "no project is open".to_owned())?;
        let relative = relative.as_ref().to_path_buf();
        project
            .save_scene(&relative, &self.scene)
            .map_err(|error| error.to_string())?;
        self.scene_path = Some(relative);
        self.saved_revision = self.revision;
        Ok(())
    }

    pub fn open_scene(&mut self, relative: impl AsRef<std::path::Path>) -> Result<(), String> {
        let project = self
            .project
            .as_ref()
            .ok_or_else(|| "no project is open".to_owned())?;
        let relative = relative.as_ref().to_path_buf();
        let scene = project
            .load_scene(&relative)
            .map_err(|error| error.to_string())?;
        self.runtime.stop();
        self.selected = scene.entities().next().map(|entity| entity.id);
        self.scene = scene;
        self.history = SceneHistory::default();
        self.scene_path = Some(relative);
        self.revision = 0;
        self.saved_revision = 0;
        self.checkpoints.clear();
        Ok(())
    }

    pub fn execute_command(&mut self, command: SceneCommand) -> bool {
        if self.history.execute(&mut self.scene, command).is_ok() {
            self.mark_dirty();
            true
        } else {
            false
        }
    }

    pub(super) fn mark_dirty(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    const CHECKPOINT_LIMIT: usize = 16;
    const CHECKPOINT_SCENE_LIMIT_BYTES: usize = 8 * 1024 * 1024;

    pub fn create_checkpoint(&mut self) -> Result<String, String> {
        let serialized = self
            .scene
            .to_json()
            .map_err(|error| format!("failed to serialize scene checkpoint: {error}"))?;
        if serialized.len() > Self::CHECKPOINT_SCENE_LIMIT_BYTES {
            return Err("scene exceeds the 8 MiB checkpoint limit".to_owned());
        }
        let id = format!("checkpoint-{}", self.next_checkpoint_id);
        self.next_checkpoint_id = self
            .next_checkpoint_id
            .checked_add(1)
            .ok_or_else(|| "checkpoint ID space exhausted".to_owned())?;
        self.checkpoints.push_back(EditorCheckpoint {
            id: id.clone(),
            scene: self.scene.clone(),
            history: self.history.clone(),
            selected: self.selected,
        });
        if self.checkpoints.len() > Self::CHECKPOINT_LIMIT {
            let _ = self.checkpoints.pop_front();
        }
        Ok(id)
    }

    pub fn restore_checkpoint(&mut self, checkpoint_id: &str) -> bool {
        let Some(checkpoint) = self
            .checkpoints
            .iter()
            .find(|checkpoint| checkpoint.id == checkpoint_id)
        else {
            return false;
        };
        let scene = checkpoint.scene.clone();
        let history = checkpoint.history.clone();
        let selected = checkpoint.selected;
        self.runtime.stop();
        self.scene = scene;
        self.history = history;
        self.selected = selected.filter(|id| self.scene.entity(*id).is_some());
        self.mark_dirty();
        true
    }

    pub fn play(&mut self) -> Result<(), krust_runtime::RuntimeError> {
        self.runtime.play(&self.scene)
    }

    pub fn stop(&mut self) -> bool {
        self.runtime.stop()
    }

    pub fn create_entity(&mut self) {
        let next_number = self.scene.len() + 1;
        let changed = self.execute_command(SceneCommand::CreateEntity {
            name: format!("Sprite {next_number}"),
        });
        if changed {
            self.selected = self.scene.entities().last().map(|entity| entity.id);
        }
    }

    pub fn delete_selected(&mut self) {
        if let Some(id) = self.selected {
            if self.execute_command(SceneCommand::DeleteEntity { id }) {
                self.selected = None;
            }
        }
    }

    fn sync_selection_after_history_change(&mut self, previous_ids: &[EntityId]) {
        if let Some(restored) = self
            .scene
            .entities()
            .find(|entity| !previous_ids.contains(&entity.id))
        {
            self.selected = Some(restored.id);
        } else if self
            .selected
            .is_some_and(|id| self.scene.entity(id).is_none())
        {
            self.selected = None;
        }
    }

    pub fn undo(&mut self) {
        let previous_ids: Vec<EntityId> = self.scene.entities().map(|entity| entity.id).collect();
        if self.history.undo(&mut self.scene).unwrap_or(false) {
            self.sync_selection_after_history_change(&previous_ids);
            self.mark_dirty();
        }
    }

    pub fn redo(&mut self) {
        let previous_ids: Vec<EntityId> = self.scene.entities().map(|entity| entity.id).collect();
        if self.history.redo(&mut self.scene).unwrap_or(false) {
            self.sync_selection_after_history_change(&previous_ids);
            self.mark_dirty();
        }
    }
}

/// Supplies the editor's temporary solid-color sprite visual for a scene node.
/// The white fallback texture (ID 0) is tinted by the renderer.
pub fn sprite_binding(entity: EntityId) -> SpriteBinding {
    const PALETTE: [[f32; 3]; 6] = [
        [0.25, 0.68, 0.82],
        [0.82, 0.55, 0.28],
        [0.43, 0.72, 0.48],
        [0.65, 0.52, 0.82],
        [0.82, 0.42, 0.46],
        [0.72, 0.74, 0.78],
    ];
    let color = PALETTE[(entity.0.saturating_sub(1) as usize) % PALETTE.len()];
    SpriteBinding {
        entity,
        texture: 0,
        size: Vec2::new(64.0, 64.0),
        source: Rect::new(Vec2::ZERO, Vec2::ONE),
        tint: Color {
            r: color[0],
            g: color[1],
            b: color[2],
            a: 1.0,
        },
        layer: 0,
        z_index: 0,
    }
}

pub struct EditorLayout {
    dock_state: DockState<EditorTab>,
}

impl Default for EditorLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorLayout {
    pub fn new() -> Self {
        let mut dock_state = DockState::new(vec![EditorTab::Viewport]);
        let surface = dock_state.main_surface_mut();
        surface.split_left(NodeIndex::root(), 0.20, vec![EditorTab::Hierarchy]);
        surface.split_right(NodeIndex::root(), 0.23, vec![EditorTab::Inspector]);
        Self { dock_state }
    }

    pub fn show(&mut self, ui: &mut Ui, document: &mut EditorDocument) {
        let style = Style::from_egui(ui.style().as_ref());
        DockArea::new(&mut self.dock_state)
            .style(style)
            .show_inside(ui, &mut EditorTabViewer { document });
    }

    pub fn tab_count(&self) -> usize {
        self.dock_state.iter_all_tabs().count()
    }
}

struct EditorTabViewer<'a> {
    document: &'a mut EditorDocument,
}

impl TabViewer for EditorTabViewer<'_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::new(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> WidgetText {
        tab.title().into()
    }

    fn clear_background(&self, tab: &Self::Tab) -> bool {
        !matches!(tab, EditorTab::Viewport)
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            EditorTab::Viewport => self.viewport(ui),
            EditorTab::Hierarchy => self.hierarchy(ui),
            EditorTab::Inspector => self.inspector(ui),
        }
    }
}

impl EditorTabViewer<'_> {
    fn viewport(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        self.document.viewport_rect = Some(rect);
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.text(
            rect.left_top() + egui::vec2(12.0, 10.0),
            egui::Align2::LEFT_TOP,
            format!(
                "{} objetos  •  {:.0}%",
                self.document.scene.len(),
                self.document.camera_zoom * 100.0
            ),
            egui::FontId::proportional(11.0),
            ui.visuals().weak_text_color(),
        );

        if response.hovered() {
            let scroll = ui.input(|input| input.raw_scroll_delta.y);
            if scroll.abs() > 0.0 {
                self.document.camera_zoom =
                    (self.document.camera_zoom * (1.0 + scroll * 0.001)).clamp(0.15, 8.0);
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let delta = response.drag_delta();
            self.document.camera_position.x -= delta.x / self.document.camera_zoom;
            self.document.camera_position.y -= delta.y / self.document.camera_zoom;
        }

        if response.clicked() {
            if let Some(pointer) = response.interact_pointer_pos() {
                let local = pointer - rect.min;
                let viewport = Vec2::new(rect.width(), rect.height());
                let camera = krust_render::Camera2D {
                    position: self.document.camera_position,
                    zoom: Vec2::new(self.document.camera_zoom, self.document.camera_zoom),
                    viewport,
                };
                let world = camera.screen_to_world(Vec2::new(local.x, local.y));
                if let Some(world) = world {
                    self.document.selected = self.document.scene.entities().find_map(|entity| {
                        let position = entity.transform.position;
                        let size = Vec2::new(64.0, 64.0);
                        (world.x >= position.x
                            && world.x <= position.x + size.x
                            && world.y >= position.y
                            && world.y <= position.y + size.y)
                            .then_some(entity.id)
                    });
                }
            }
        }

        if let Some(id) = self.document.selected {
            if let Some(entity) = self.document.scene.entity(id) {
                let camera = krust_render::Camera2D {
                    position: self.document.camera_position,
                    zoom: Vec2::new(self.document.camera_zoom, self.document.camera_zoom),
                    viewport: Vec2::new(rect.width(), rect.height()),
                };
                let screen = camera.world_to_screen(entity.transform.position);
                let top_left = rect.min + egui::vec2(screen.x, screen.y);
                let size = egui::vec2(
                    64.0 * self.document.camera_zoom,
                    64.0 * self.document.camera_zoom,
                );
                painter.rect_stroke(
                    egui::Rect::from_min_size(top_left, size).expand(3.0),
                    1.0,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 185, 220)),
                );
            }
        }
    }

    fn hierarchy(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Cena");
            if ui
                .small_button("+")
                .on_hover_text("Adicionar sprite")
                .clicked()
            {
                self.document.create_entity();
            }
        });
        ui.separator();
        if self.document.scene.is_empty() {
            ui.label("Cena vazia.");
        } else {
            let entities: Vec<(EntityId, String)> = self
                .document
                .scene
                .entities()
                .map(|entity| (entity.id, entity.name.clone()))
                .collect();
            for (id, name) in entities {
                let selected = self.document.selected == Some(id);
                if ui
                    .selectable_label(selected, format!("▣  {name}"))
                    .clicked()
                {
                    self.document.selected = Some(id);
                }
            }
        }
    }

    fn inspector(&mut self, ui: &mut Ui) {
        ui.heading("Propriedades");
        ui.separator();
        let Some(id) = self.document.selected else {
            ui.label("Selecione um objeto na Hierarchy.");
            return;
        };
        let Some(entity) = self.document.scene.entity(id).cloned() else {
            self.document.selected = None;
            ui.label("Objeto não encontrado.");
            return;
        };

        ui.label(format!("ID  {}", id.0));
        let mut name = entity.name;
        ui.label("Nome");
        if ui.text_edit_singleline(&mut name).changed() {
            self.document
                .execute_command(SceneCommand::SetName { id, name });
        }
        ui.add_space(8.0);
        ui.strong("Transform");
        ui.separator();
        let mut transform = entity.transform;
        ui.label("Posição");
        ui.horizontal(|ui| {
            ui.label("X");
            ui.add(egui::DragValue::new(&mut transform.position.x).speed(1.0));
            ui.label("Y");
            ui.add(egui::DragValue::new(&mut transform.position.y).speed(1.0));
        });
        ui.label("Rotação (rad)");
        ui.add(egui::DragValue::new(&mut transform.rotation_radians).speed(0.01));
        ui.label("Escala");
        ui.horizontal(|ui| {
            ui.label("X");
            ui.add(egui::DragValue::new(&mut transform.scale.x).speed(0.01));
            ui.label("Y");
            ui.add(egui::DragValue::new(&mut transform.scale.y).speed(0.01));
        });
        if transform != entity.transform {
            self.document
                .execute_command(SceneCommand::SetTransform { id, transform });
        }
        ui.add_space(12.0);
        if ui.button("Excluir objeto").clicked() {
            self.document.delete_selected();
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

    #[test]
    fn document_creates_selects_and_deletes_entities() {
        let mut document = EditorDocument::default();
        assert_eq!(document.scene.len(), 1);
        document.create_entity();
        let selected = document.selected.expect("new entity selected");
        assert_eq!(document.scene.len(), 2);
        document.delete_selected();
        assert_eq!(document.scene.len(), 1);
        assert!(document.scene.entity(selected).is_none());
    }

    #[test]
    fn undo_and_redo_keep_selection_in_sync_with_entity_changes() {
        let mut document = EditorDocument::default();
        let original = document.selected.expect("default entity selected");

        document.delete_selected();
        assert!(document.selected.is_none());
        document.undo();
        assert_eq!(document.selected, Some(original));

        document.redo();
        assert!(document.selected.is_none());
        document.undo();
        assert_eq!(document.selected, Some(original));

        document.create_entity();
        let created = document.selected.expect("created entity selected");
        document.undo();
        assert!(document.selected.is_none());
        document.redo();
        assert_eq!(document.selected, Some(created));
    }

    #[test]
    fn play_and_stop_use_a_separate_runtime_scene() {
        let mut document = EditorDocument::default();
        document.play().expect("runtime starts");
        assert!(document.runtime.is_running());
        document.stop();
        assert!(!document.runtime.is_running());
        assert_eq!(document.scene.len(), 1);
    }
}
