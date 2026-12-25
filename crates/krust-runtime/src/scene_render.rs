//! Converts scene transforms and explicit sprite bindings into renderer batches.

use std::collections::BTreeSet;

use krust_core::{EntityId, Scene};
use krust_math::{Rect, Vec2};
use krust_render::{build_batches, Color, RenderBatch, SpriteDraw};

/// Visual data supplied by the asset/component layer for one scene entity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteBinding {
    pub entity: EntityId,
    pub texture: u64,
    /// Unscaled sprite dimensions in world units.
    pub size: Vec2,
    /// Normalized UV rectangle.
    pub source: Rect,
    pub tint: Color,
    pub layer: i32,
    pub z_index: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SceneRenderError {
    DuplicateEntity(EntityId),
    MissingEntity(EntityId),
    InvalidTransform(EntityId),
    InvalidSpriteSize(EntityId),
    InvalidTint(EntityId),
}

impl std::fmt::Display for SceneRenderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateEntity(id) => {
                write!(formatter, "duplicate sprite binding for entity {}", id.0)
            }
            Self::MissingEntity(id) => write!(
                formatter,
                "sprite binding references missing entity {}",
                id.0
            ),
            Self::InvalidTransform(id) => {
                write!(formatter, "entity {} has a non-finite transform", id.0)
            }
            Self::InvalidSpriteSize(id) => write!(
                formatter,
                "entity {} has an invalid sprite size or scale",
                id.0
            ),
            Self::InvalidTint(id) => {
                write!(formatter, "entity {} has a non-finite sprite tint", id.0)
            }
        }
    }
}

impl std::error::Error for SceneRenderError {}

/// Builds stable renderer batches from a scene and its externally resolved sprite visuals.
///
/// Entities without a binding are intentionally omitted. Asset IDs must already be
/// registered with the selected renderer before the batches are submitted.
pub fn build_scene_batches(
    scene: &Scene,
    bindings: &[SpriteBinding],
) -> Result<Vec<RenderBatch>, SceneRenderError> {
    let mut seen = BTreeSet::new();
    let mut sprites = Vec::with_capacity(bindings.len());

    for binding in bindings {
        if !seen.insert(binding.entity) {
            return Err(SceneRenderError::DuplicateEntity(binding.entity));
        }

        let entity = scene
            .entity(binding.entity)
            .ok_or(SceneRenderError::MissingEntity(binding.entity))?;
        let transform = entity.transform;

        if !transform.position.is_finite()
            || !transform.scale.is_finite()
            || !transform.rotation_radians.is_finite()
        {
            return Err(SceneRenderError::InvalidTransform(binding.entity));
        }

        let size = Vec2::new(
            binding.size.x * transform.scale.x,
            binding.size.y * transform.scale.y,
        );
        if !binding.size.is_finite()
            || binding.size.x <= 0.0
            || binding.size.y <= 0.0
            || !size.is_finite()
            || size.x <= 0.0
            || size.y <= 0.0
        {
            return Err(SceneRenderError::InvalidSpriteSize(binding.entity));
        }

        if !binding.tint.r.is_finite()
            || !binding.tint.g.is_finite()
            || !binding.tint.b.is_finite()
            || !binding.tint.a.is_finite()
        {
            return Err(SceneRenderError::InvalidTint(binding.entity));
        }

        sprites.push(SpriteDraw {
            texture: binding.texture,
            position: transform.position,
            size,
            rotation_radians: transform.rotation_radians,
            source: binding.source,
            tint: binding.tint,
            layer: binding.layer,
            z_index: binding.z_index,
            insertion_order: binding.entity.0,
        });
    }

    Ok(build_batches(sprites))
}

#[cfg(test)]
mod tests {
    use super::*;
    use krust_core::Transform2;
    use krust_render::{FrameSize, NullRenderer, Renderer};

    fn binding(entity: EntityId, texture: u64) -> SpriteBinding {
        SpriteBinding {
            entity,
            texture,
            size: Vec2::new(16.0, 12.0),
            source: Rect::new(Vec2::ZERO, Vec2::ONE),
            tint: Color::WHITE,
            layer: 0,
            z_index: 0,
        }
    }

    #[test]
    fn scene_transforms_become_sorted_batches_and_submit_headlessly() {
        let mut scene = Scene::new();
        let player = scene.create_entity("Player");
        let background = scene.create_entity("Background");
        scene.entity_mut(player).expect("player").transform = Transform2 {
            position: Vec2::new(20.0, 30.0),
            rotation_radians: 0.5,
            scale: Vec2::new(2.0, 1.5),
        };

        let batches = build_scene_batches(&scene, &[binding(player, 7), binding(background, 3)])
            .expect("scene batches");

        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].texture, 7);
        assert_eq!(batches[0].sprites[0].position, Vec2::new(20.0, 30.0));
        assert_eq!(batches[0].sprites[0].size, Vec2::new(32.0, 18.0));
        assert_eq!(batches[0].sprites[0].rotation_radians, 0.5);

        let mut renderer = NullRenderer::default();
        renderer
            .begin_frame(FrameSize {
                width: 320,
                height: 180,
            })
            .expect("begin frame");
        renderer.submit(&batches).expect("submit");
        renderer.end_frame().expect("end frame");
        assert_eq!(renderer.frame_count(), 1);
        assert_eq!(renderer.last_batches(), batches);
    }

    #[test]
    fn invalid_and_duplicate_bindings_are_rejected() {
        let mut scene = Scene::new();
        let entity = scene.create_entity("Sprite");
        let duplicate = build_scene_batches(&scene, &[binding(entity, 1), binding(entity, 2)]);
        assert_eq!(duplicate, Err(SceneRenderError::DuplicateEntity(entity)));

        let missing = build_scene_batches(&scene, &[binding(EntityId(999), 1)]);
        assert_eq!(missing, Err(SceneRenderError::MissingEntity(EntityId(999))));

        let mut invalid = binding(entity, 1);
        invalid.size.x = 0.0;
        assert_eq!(
            build_scene_batches(&scene, &[invalid]),
            Err(SceneRenderError::InvalidSpriteSize(entity))
        );
    }
}
