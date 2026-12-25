//! Renderer- and editor-independent scene model and command history.

use std::collections::BTreeMap;

use krust_math::Vec2;
use serde::{Deserialize, Serialize};

/// Stable identifier for an entity inside a project.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub u64);

/// Basic 2D transform stored in scene data.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform2 {
    pub position: Vec2,
    pub rotation_radians: f32,
    pub scale: Vec2,
}

impl Default for Transform2 {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            rotation_radians: 0.0,
            scale: Vec2::ONE,
        }
    }
}

/// An entity is currently a named node with a transform.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub name: String,
    pub transform: Transform2,
}

/// Serializable, versioned scene document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub schema_version: u32,
    next_entity_id: u64,
    entities: BTreeMap<EntityId, Entity>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn new() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            next_entity_id: 1,
            entities: BTreeMap::new(),
        }
    }

    pub fn create_entity(&mut self, name: impl Into<String>) -> EntityId {
        let id = EntityId(self.next_entity_id);
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        self.entities.insert(
            id,
            Entity {
                id,
                name: name.into(),
                transform: Transform2::default(),
            },
        );
        id
    }

    pub fn remove_entity(&mut self, id: EntityId) -> Option<Entity> {
        self.entities.remove(&id)
    }

    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn entity_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.get_mut(&id)
    }

    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, SceneLoadError> {
        let scene: Self = serde_json::from_str(json).map_err(SceneLoadError::InvalidJson)?;
        if scene.schema_version != Self::SCHEMA_VERSION {
            return Err(SceneLoadError::UnsupportedSchema(scene.schema_version));
        }
        Ok(scene)
    }
}

/// Typed mutations accepted by the shared scene domain layer.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneCommand {
    CreateEntity { name: String },
    DeleteEntity { id: EntityId },
    SetName { id: EntityId, name: String },
    SetTransform { id: EntityId, transform: Transform2 },
    RestoreEntity { entity: Entity },
}

impl SceneCommand {
    fn apply(self, scene: &mut Scene) -> Result<Self, SceneCommandError> {
        match self {
            Self::CreateEntity { name } => {
                let id = scene.create_entity(name);
                Ok(Self::DeleteEntity { id })
            }
            Self::DeleteEntity { id } => {
                let entity = scene
                    .remove_entity(id)
                    .ok_or(SceneCommandError::EntityNotFound(id))?;
                Ok(Self::RestoreEntity { entity })
            }
            Self::SetName { id, name } => {
                let entity = scene
                    .entity_mut(id)
                    .ok_or(SceneCommandError::EntityNotFound(id))?;
                let previous = std::mem::replace(&mut entity.name, name);
                Ok(Self::SetName { id, name: previous })
            }
            Self::SetTransform { id, transform } => {
                if !transform_is_finite(transform) {
                    return Err(SceneCommandError::InvalidTransform);
                }
                let entity = scene
                    .entity_mut(id)
                    .ok_or(SceneCommandError::EntityNotFound(id))?;
                let previous = std::mem::replace(&mut entity.transform, transform);
                Ok(Self::SetTransform {
                    id,
                    transform: previous,
                })
            }
            Self::RestoreEntity { entity } => {
                if scene.entities.contains_key(&entity.id) {
                    return Err(SceneCommandError::EntityAlreadyExists(entity.id));
                }
                scene.next_entity_id = scene.next_entity_id.max(entity.id.0.saturating_add(1));
                let id = entity.id;
                scene.entities.insert(id, entity);
                Ok(Self::DeleteEntity { id })
            }
        }
    }

    fn coalesces_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SetName { id: left, .. }, Self::SetName { id: right, .. })
            | (Self::SetTransform { id: left, .. }, Self::SetTransform { id: right, .. }) => {
                left == right
            }
            _ => false,
        }
    }
}

fn transform_is_finite(transform: Transform2) -> bool {
    transform.position.x.is_finite()
        && transform.position.y.is_finite()
        && transform.rotation_radians.is_finite()
        && transform.scale.x.is_finite()
        && transform.scale.y.is_finite()
}

/// Bounded undo/redo history shared by editor and external typed tools.
#[derive(Clone, Debug, Default)]
pub struct SceneHistory {
    undo: Vec<SceneCommand>,
    redo: Vec<SceneCommand>,
}

impl SceneHistory {
    const LIMIT: usize = 256;

    pub fn execute(
        &mut self,
        scene: &mut Scene,
        command: SceneCommand,
    ) -> Result<(), SceneCommandError> {
        let inverse = command.apply(scene)?;
        if !self
            .undo
            .last()
            .is_some_and(|previous| previous.coalesces_with(&inverse))
        {
            if self.undo.len() == Self::LIMIT {
                self.undo.remove(0);
            }
            self.undo.push(inverse);
        }
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self, scene: &mut Scene) -> Result<bool, SceneCommandError> {
        let Some(command) = self.undo.pop() else {
            return Ok(false);
        };
        let retry = command.clone();
        match command.apply(scene) {
            Ok(inverse) => {
                self.redo.push(inverse);
                Ok(true)
            }
            Err(error) => {
                self.undo.push(retry);
                Err(error)
            }
        }
    }

    pub fn redo(&mut self, scene: &mut Scene) -> Result<bool, SceneCommandError> {
        let Some(command) = self.redo.pop() else {
            return Ok(false);
        };
        let retry = command.clone();
        match command.apply(scene) {
            Ok(inverse) => {
                self.undo.push(inverse);
                Ok(true)
            }
            Err(error) => {
                self.redo.push(retry);
                Err(error)
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SceneCommandError {
    EntityNotFound(EntityId),
    EntityAlreadyExists(EntityId),
    InvalidTransform,
}

impl std::fmt::Display for SceneCommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EntityNotFound(id) => write!(formatter, "entity {} was not found", id.0),
            Self::EntityAlreadyExists(id) => write!(formatter, "entity {} already exists", id.0),
            Self::InvalidTransform => write!(formatter, "transform contains a non-finite value"),
        }
    }
}

impl std::error::Error for SceneCommandError {}

#[derive(Debug)]
pub enum SceneLoadError {
    InvalidJson(serde_json::Error),
    UnsupportedSchema(u32),
}

impl std::fmt::Display for SceneLoadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(error) => write!(formatter, "invalid scene JSON: {error}"),
            Self::UnsupportedSchema(version) => {
                write!(formatter, "unsupported scene schema version: {version}")
            }
        }
    }
}

impl std::error::Error for SceneLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidJson(error) => Some(error),
            Self::UnsupportedSchema(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EntityId, Scene, SceneCommand, SceneCommandError, SceneHistory, Transform2};
    use krust_math::Vec2;

    #[test]
    fn entity_ids_are_stable_and_monotonic() {
        let mut scene = Scene::new();
        let first = scene.create_entity("Player");
        let second = scene.create_entity("Camera");
        assert_eq!(first, EntityId(1));
        assert_eq!(second, EntityId(2));
        assert!(scene.remove_entity(first).is_some());
        assert_eq!(scene.create_entity("Enemy"), EntityId(3));
    }

    #[test]
    fn scene_round_trips_through_versioned_json() {
        let mut scene = Scene::new();
        let id = scene.create_entity("Player");
        scene
            .entity_mut(id)
            .expect("entity exists")
            .transform
            .position = Vec2::new(12.0, 8.0);
        let json = scene.to_json().expect("scene serializes");
        let restored = Scene::from_json(&json).expect("scene loads");
        assert_eq!(restored, scene);
    }

    #[test]
    fn unsupported_schema_is_rejected() {
        let error = Scene::from_json(r#"{"schema_version":99,"next_entity_id":1,"entities":{}}"#)
            .expect_err("future schema must be rejected");
        assert!(error.to_string().contains("99"));
    }

    #[test]
    fn command_history_undoes_and_redoes_entity_creation() {
        let mut scene = Scene::new();
        let mut history = SceneHistory::default();
        history
            .execute(
                &mut scene,
                SceneCommand::CreateEntity {
                    name: "Player".to_owned(),
                },
            )
            .expect("create command succeeds");
        assert_eq!(scene.len(), 1);
        assert!(history.undo(&mut scene).expect("undo succeeds"));
        assert!(scene.is_empty());
        assert!(history.redo(&mut scene).expect("redo succeeds"));
        assert_eq!(
            scene.entity(EntityId(1)).map(|entity| entity.name.as_str()),
            Some("Player")
        );
    }

    #[test]
    fn command_history_coalesces_continuous_property_edits() {
        let mut scene = Scene::new();
        let id = scene.create_entity("Sprite");
        let mut history = SceneHistory::default();
        history
            .execute(
                &mut scene,
                SceneCommand::SetName {
                    id,
                    name: "S".to_owned(),
                },
            )
            .expect("first edit succeeds");
        history
            .execute(
                &mut scene,
                SceneCommand::SetName {
                    id,
                    name: "Sprite final".to_owned(),
                },
            )
            .expect("second edit succeeds");
        history.undo(&mut scene).expect("undo succeeds");
        assert_eq!(
            scene.entity(id).map(|entity| entity.name.as_str()),
            Some("Sprite")
        );
    }

    #[test]
    fn invalid_transforms_are_rejected_without_mutating_scene() {
        let mut scene = Scene::new();
        let id = scene.create_entity("Sprite");
        let mut history = SceneHistory::default();
        let result = history.execute(
            &mut scene,
            SceneCommand::SetTransform {
                id,
                transform: Transform2 {
                    position: Vec2::new(f32::NAN, 0.0),
                    ..Transform2::default()
                },
            },
        );
        assert_eq!(result, Err(SceneCommandError::InvalidTransform));
        assert_eq!(
            scene.entity(id).expect("entity exists").transform,
            Transform2::default()
        );
    }
}
