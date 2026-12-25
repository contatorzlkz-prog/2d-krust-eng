//! Backend-independent 2D render preparation and rendering backends.

mod wgpu_backend;

pub use wgpu_backend::{CapturedFrame, WgpuRenderer};

use krust_math::{Rect, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera2D {
    pub position: Vec2,
    pub zoom: Vec2,
    pub viewport: Vec2,
}

impl Camera2D {
    pub fn new(viewport: Vec2) -> Self {
        Self {
            position: Vec2::ZERO,
            zoom: Vec2::ONE,
            viewport,
        }
    }

    /// Converts world coordinates to screen coordinates (Y grows downward).
    pub fn world_to_screen(self, world: Vec2) -> Vec2 {
        Vec2::new(
            (world.x - self.position.x) * self.zoom.x + self.viewport.x * 0.5,
            (world.y - self.position.y) * self.zoom.y + self.viewport.y * 0.5,
        )
    }

    pub fn screen_to_world(self, screen: Vec2) -> Option<Vec2> {
        if self.zoom.x.abs() <= f32::EPSILON || self.zoom.y.abs() <= f32::EPSILON {
            return None;
        }
        Some(Vec2::new(
            (screen.x - self.viewport.x * 0.5) / self.zoom.x + self.position.x,
            (screen.y - self.viewport.y * 0.5) / self.zoom.y + self.position.y,
        ))
    }

    pub fn visible_world_rect(self) -> Option<Rect> {
        if self.zoom.x.abs() <= f32::EPSILON || self.zoom.y.abs() <= f32::EPSILON {
            return None;
        }
        let half = Vec2::new(
            self.viewport.x / self.zoom.x.abs() * 0.5,
            self.viewport.y / self.zoom.y.abs() * 0.5,
        );
        Some(Rect::new(self.position - half, half * 2.0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpriteDraw {
    pub texture: u64,
    pub position: Vec2,
    pub size: Vec2,
    pub rotation_radians: f32,
    pub source: Rect,
    pub tint: Color,
    pub layer: i32,
    pub z_index: i32,
    pub insertion_order: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderBatch {
    pub texture: u64,
    pub layer: i32,
    pub z_index: i32,
    pub sprites: Vec<SpriteDraw>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RenderError {
    InvalidFrameSize,
    Backend(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFrameSize => write!(f, "frame dimensions must be positive"),
            Self::Backend(message) => write!(f, "renderer backend error: {message}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Renderer contract. Implementations receive already sorted and batched sprites.
pub trait Renderer {
    fn begin_frame(&mut self, size: FrameSize) -> Result<(), RenderError>;
    fn submit(&mut self, batches: &[RenderBatch]) -> Result<(), RenderError>;
    fn end_frame(&mut self) -> Result<(), RenderError>;
}

/// Headless backend used by tests and tools that do not have a GPU.
#[derive(Default)]
pub struct NullRenderer {
    frame_size: Option<FrameSize>,
    last_batches: Vec<RenderBatch>,
    frame_count: u64,
}

impl NullRenderer {
    pub fn last_batches(&self) -> &[RenderBatch] {
        &self.last_batches
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    pub fn frame_size(&self) -> Option<FrameSize> {
        self.frame_size
    }
}

impl Renderer for NullRenderer {
    fn begin_frame(&mut self, size: FrameSize) -> Result<(), RenderError> {
        if size.width == 0 || size.height == 0 {
            return Err(RenderError::InvalidFrameSize);
        }
        self.frame_size = Some(size);
        self.last_batches.clear();
        Ok(())
    }

    fn submit(&mut self, batches: &[RenderBatch]) -> Result<(), RenderError> {
        if self.frame_size.is_none() {
            return Err(RenderError::Backend(
                "begin_frame was not called".into(),
            ));
        }
        self.last_batches.extend_from_slice(batches);
        Ok(())
    }

    fn end_frame(&mut self) -> Result<(), RenderError> {
        if self.frame_size.is_none() {
            return Err(RenderError::Backend(
                "begin_frame was not called".into(),
            ));
        }
        self.frame_count = self.frame_count.saturating_add(1);
        self.frame_size = None;
        Ok(())
    }
}

/// Sorts sprites by layer, z-index and insertion order, then groups adjacent texture runs.
pub fn build_batches(mut sprites: Vec<SpriteDraw>) -> Vec<RenderBatch> {
    sprites.sort_by_key(|sprite| (sprite.layer, sprite.z_index, sprite.insertion_order));
    let mut batches: Vec<RenderBatch> = Vec::new();

    for sprite in sprites {
        let append = batches.last().is_some_and(|batch| {
            batch.texture == sprite.texture
                && batch.layer == sprite.layer
                && batch.z_index == sprite.z_index
        });

        if append {
            if let Some(batch) = batches.last_mut() {
                batch.sprites.push(sprite);
            }
        } else {
            batches.push(RenderBatch {
                texture: sprite.texture,
                layer: sprite.layer,
                z_index: sprite.z_index,
                sprites: vec![sprite],
            });
        }
    }

    batches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite(texture: u64, layer: i32, z: i32, order: u64) -> SpriteDraw {
        SpriteDraw {
            texture,
            position: Vec2::ZERO,
            size: Vec2::ONE,
            rotation_radians: 0.0,
            source: Rect::new(Vec2::ZERO, Vec2::ONE),
            tint: Color::WHITE,
            layer,
            z_index: z,
            insertion_order: order,
        }
    }

    #[test]
    fn camera_round_trips_world_and_screen() {
        let mut camera = Camera2D::new(Vec2::new(800.0, 600.0));
        camera.position = Vec2::new(10.0, 20.0);
        camera.zoom = Vec2::new(2.0, 2.0);
        let world = Vec2::new(15.0, 25.0);
        let screen = camera.world_to_screen(world);
        assert_eq!(screen, Vec2::new(410.0, 310.0));
        assert_eq!(camera.screen_to_world(screen), Some(world));
    }

    #[test]
    fn batches_preserve_visual_order() {
        let batches = build_batches(vec![
            sprite(2, 0, 1, 2),
            sprite(1, 0, 0, 1),
            sprite(3, 0, 1, 3),
        ]);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].texture, 1);
        assert_eq!(batches[1].texture, 2);
        assert_eq!(batches[2].texture, 3);
    }

    #[test]
    fn null_backend_records_headless_frame() {
        let mut renderer = NullRenderer::default();
        renderer
            .begin_frame(FrameSize {
                width: 320,
                height: 180,
            })
            .expect("begin");
        renderer
            .submit(&build_batches(vec![sprite(7, 0, 0, 0)]))
            .expect("submit");
        renderer.end_frame().expect("end");
        assert_eq!(renderer.frame_count(), 1);
        assert_eq!(renderer.last_batches().len(), 1);
    }
}
