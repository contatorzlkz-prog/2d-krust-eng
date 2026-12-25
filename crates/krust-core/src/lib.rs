//! Renderer- and editor-independent scene model.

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
    use super::{EntityId, Scene};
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
}
