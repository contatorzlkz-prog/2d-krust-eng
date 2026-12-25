//! Small, editor-independent runtime session and fixed-step game loop.

mod scene_render;

pub use scene_render::{build_scene_batches, SceneRenderError, SpriteBinding};

#[derive(Clone, Debug, PartialEq)]
pub enum RuntimeRenderError {
    NotRunning,
    Scene(SceneRenderError),
    Renderer(RenderError),
}

impl std::fmt::Display for RuntimeRenderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRunning => write!(formatter, "runtime session is not running"),
            Self::Scene(error) => write!(formatter, "scene render preparation failed: {error}"),
            Self::Renderer(error) => write!(formatter, "rendering failed: {error}"),
        }
    }
}

impl std::error::Error for RuntimeRenderError {}

use krust_core::Scene;
use krust_render::{FrameSize, RenderError, Renderer};

/// Keyboard keys exposed by the platform adapter to gameplay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Key {
    Left = 0,
    Right = 1,
    Up = 2,
    Down = 3,
    Space = 4,
    Escape = 5,
}

impl Key {
    const fn mask(self) -> u16 {
        1_u16 << (self as u8)
    }
}

/// Immutable input snapshot for one rendered frame.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InputState {
    down: u16,
    just_pressed: u16,
    just_released: u16,
}

impl InputState {
    pub fn set_key(&mut self, key: Key, is_down: bool) {
        let mask = key.mask();
        let was_down = self.down & mask != 0;
        if is_down && !was_down {
            self.just_pressed |= mask;
            self.just_released &= !mask;
            self.down |= mask;
        } else if !is_down && was_down {
            self.just_released |= mask;
            self.down &= !mask;
        }
    }

    pub const fn is_down(self, key: Key) -> bool {
        self.down & key.mask() != 0
    }

    pub const fn just_pressed(self, key: Key) -> bool {
        self.just_pressed & key.mask() != 0
    }

    pub const fn just_released(self, key: Key) -> bool {
        self.just_released & key.mask() != 0
    }

    /// Clears frame-edge events while preserving held keys.
    pub fn begin_frame(&mut self) {
        self.just_pressed = 0;
        self.just_released = 0;
    }
}

/// Gameplay logic updated at a fixed simulation frequency.
pub trait GameLogic {
    fn fixed_update(&mut self, scene: &mut Scene, input: InputState, delta_seconds: f32);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeState {
    Stopped,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameAdvance {
    pub fixed_steps: u32,
    /// Fraction of the next fixed step, in the range [0, 1).
    pub interpolation_alpha: f32,
    pub dropped_time: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RuntimeError {
    AlreadyRunning,
    NotRunning,
    InvalidDelta,
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning => write!(formatter, "runtime session is already running"),
            Self::NotRunning => write!(formatter, "runtime session is not running"),
            Self::InvalidDelta => {
                write!(formatter, "frame delta must be finite and non-negative")
            }
        }
    }
}

impl std::error::Error for RuntimeError {}

/// Owns a disposable runtime copy of the edited scene.
pub struct RuntimeSession {
    scene: Option<Scene>,
    accumulator: f64,
    fixed_delta: f64,
    max_frame_delta: f64,
    max_steps_per_frame: u32,
    tick_count: u64,
    pending_input: InputState,
}

impl Default for RuntimeSession {
    fn default() -> Self {
        Self::new(60.0)
    }
}

impl RuntimeSession {
    pub fn new(ticks_per_second: f64) -> Self {
        let rate = if ticks_per_second.is_finite() && ticks_per_second > 0.0 {
            ticks_per_second.clamp(1.0, 1_000.0)
        } else {
            60.0
        };
        Self {
            scene: None,
            accumulator: 0.0,
            fixed_delta: 1.0 / rate,
            max_frame_delta: 0.25,
            max_steps_per_frame: 8,
            tick_count: 0,
            pending_input: InputState::default(),
        }
    }

    pub fn state(&self) -> RuntimeState {
        if self.is_running() {
            RuntimeState::Running
        } else {
            RuntimeState::Stopped
        }
    }

    pub fn is_running(&self) -> bool {
        self.scene.is_some()
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    pub fn scene_mut(&mut self) -> Option<&mut Scene> {
        self.scene.as_mut()
    }

    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Fixed simulation step in seconds.
    pub fn fixed_delta_seconds(&self) -> f64 {
        self.fixed_delta
    }

    /// Renders the current runtime scene through the selected backend.
    /// Sprite texture IDs must already be registered with that renderer.
    pub fn render<R: Renderer>(
        &self,
        size: FrameSize,
        bindings: &[SpriteBinding],
        renderer: &mut R,
    ) -> Result<(), RuntimeRenderError> {
        let scene = self.scene.as_ref().ok_or(RuntimeRenderError::NotRunning)?;
        let batches = build_scene_batches(scene, bindings).map_err(RuntimeRenderError::Scene)?;
        renderer
            .begin_frame(size)
            .map_err(RuntimeRenderError::Renderer)?;
        renderer
            .submit(&batches)
            .map_err(RuntimeRenderError::Renderer)?;
        renderer.end_frame().map_err(RuntimeRenderError::Renderer)
    }

    pub fn play(&mut self, edit_scene: &Scene) -> Result<(), RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::AlreadyRunning);
        }
        self.scene = Some(edit_scene.clone());
        self.accumulator = 0.0;
        self.tick_count = 0;
        self.pending_input = InputState::default();
        Ok(())
    }

    /// Stops the game and discards runtime-only scene mutations.
    pub fn stop(&mut self) -> bool {
        let was_running = self.scene.take().is_some();
        self.accumulator = 0.0;
        self.tick_count = 0;
        self.pending_input = InputState::default();
        was_running
    }

    pub fn advance<G: GameLogic>(
        &mut self,
        frame_delta: f64,
        input: InputState,
        game: &mut G,
    ) -> Result<FrameAdvance, RuntimeError> {
        if !self.is_running() {
            return Err(RuntimeError::NotRunning);
        }
        if !frame_delta.is_finite() || frame_delta < 0.0 {
            return Err(RuntimeError::InvalidDelta);
        }

        self.pending_input.down = input.down;
        self.pending_input.just_pressed |= input.just_pressed;
        self.pending_input.just_released |= input.just_released;

        let accepted_delta = frame_delta.min(self.max_frame_delta);
        let mut dropped_time = frame_delta - accepted_delta;
        self.accumulator += accepted_delta;
        let mut fixed_steps = 0;

        while self.accumulator >= self.fixed_delta && fixed_steps < self.max_steps_per_frame {
            if let Some(scene) = self.scene.as_mut() {
                game.fixed_update(scene, self.pending_input, self.fixed_delta as f32);
            }
            self.pending_input.begin_frame();
            self.accumulator -= self.fixed_delta;
            fixed_steps += 1;
            self.tick_count = self.tick_count.saturating_add(1);
        }

        if self.accumulator >= self.fixed_delta {
            let retained = self.accumulator % self.fixed_delta;
            dropped_time += self.accumulator - retained;
            self.accumulator = retained;
        }

        Ok(FrameAdvance {
            fixed_steps,
            interpolation_alpha: (self.accumulator / self.fixed_delta) as f32,
            dropped_time,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MoveRight;

    impl GameLogic for MoveRight {
        fn fixed_update(&mut self, scene: &mut Scene, input: InputState, delta_seconds: f32) {
            if input.is_down(Key::Right) {
                if let Some(entity) = scene.entity_mut(krust_core::EntityId(1)) {
                    entity.transform.position.x += 100.0 * delta_seconds;
                }
            }
        }
    }

    #[test]
    fn play_uses_a_copy_and_stop_discards_runtime_changes() {
        let mut edit_scene = Scene::new();
        let player = edit_scene.create_entity("Player");
        let mut runtime = RuntimeSession::default();
        runtime.play(&edit_scene).expect("play");
        runtime
            .scene_mut()
            .expect("runtime scene")
            .entity_mut(player)
            .expect("player")
            .name = "Changed".into();
        assert_eq!(
            edit_scene.entity(player).expect("editor player").name,
            "Player"
        );
        assert!(runtime.stop());
        assert_eq!(runtime.state(), RuntimeState::Stopped);
    }

    #[test]
    fn runtime_scene_can_be_rendered_headlessly() {
        use krust_math::{Rect, Vec2};
        use krust_render::{Color, NullRenderer};

        let mut scene = Scene::new();
        let player = scene.create_entity("Player");
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        let bindings = [SpriteBinding {
            entity: player,
            texture: 0,
            size: Vec2::new(16.0, 16.0),
            source: Rect::new(Vec2::ZERO, Vec2::ONE),
            tint: Color::WHITE,
            layer: 0,
            z_index: 0,
        }];
        let mut renderer = NullRenderer::default();

        runtime
            .render(
                FrameSize {
                    width: 320,
                    height: 180,
                },
                &bindings,
                &mut renderer,
            )
            .expect("render runtime scene");

        assert_eq!(renderer.frame_count(), 1);
        assert_eq!(renderer.last_batches().len(), 1);
    }

    #[test]
    fn tick_rate_is_finite_and_bounded() {
        let too_slow = RuntimeSession::new(f64::MIN_POSITIVE);
        let too_fast = RuntimeSession::new(f64::MAX);
        let invalid = RuntimeSession::new(f64::NAN);
        assert_eq!(too_slow.fixed_delta_seconds(), 1.0);
        assert_eq!(too_fast.fixed_delta_seconds(), 0.001);
        assert!((invalid.fixed_delta_seconds() - 1.0 / 60.0).abs() < 1e-12);
    }

    #[test]
    fn play_cannot_start_twice_and_advance_requires_play() {
        let scene = Scene::new();
        let mut runtime = RuntimeSession::default();
        assert_eq!(
            runtime.advance(1.0 / 60.0, InputState::default(), &mut MoveRight),
            Err(RuntimeError::NotRunning)
        );
        runtime.play(&scene).expect("first play");
        assert_eq!(runtime.play(&scene), Err(RuntimeError::AlreadyRunning));
    }

    #[test]
    fn fixed_loop_runs_expected_number_of_ticks() {
        let mut scene = Scene::new();
        scene.create_entity("Player");
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        let mut game = MoveRight;
        let mut input = InputState::default();
        input.set_key(Key::Right, true);
        let result = runtime
            .advance(1.0 / 30.0, input, &mut game)
            .expect("advance");
        assert_eq!(result.fixed_steps, 2);
        assert_eq!(runtime.tick_count(), 2);
        let x = runtime
            .scene()
            .expect("runtime scene")
            .entity(krust_core::EntityId(1))
            .expect("player")
            .transform
            .position
            .x;
        assert!((x - 100.0 / 30.0).abs() < 1e-5);
    }

    #[test]
    fn excessive_frame_time_is_bounded() {
        let scene = Scene::new();
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        let result = runtime
            .advance(1.0, InputState::default(), &mut MoveRight)
            .expect("advance");
        assert_eq!(result.fixed_steps, 8);
        assert!(result.dropped_time > 0.0);
        assert!(result.interpolation_alpha >= 0.0 && result.interpolation_alpha < 1.0);
    }

    #[test]
    fn invalid_delta_is_rejected() {
        let scene = Scene::new();
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        assert_eq!(
            runtime.advance(f64::NAN, InputState::default(), &mut MoveRight),
            Err(RuntimeError::InvalidDelta)
        );
        assert_eq!(
            runtime.advance(-0.1, InputState::default(), &mut MoveRight),
            Err(RuntimeError::InvalidDelta)
        );
    }

    struct CountPresses(u32);

    impl GameLogic for CountPresses {
        fn fixed_update(&mut self, _scene: &mut Scene, input: InputState, _delta_seconds: f32) {
            if input.just_pressed(Key::Space) {
                self.0 += 1;
            }
        }
    }

    #[test]
    fn input_edges_wait_for_a_tick_and_fire_only_once() {
        let scene = Scene::new();
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        let mut game = CountPresses(0);
        let mut input = InputState::default();
        input.set_key(Key::Space, true);

        assert_eq!(
            runtime
                .advance(1.0 / 120.0, input, &mut game)
                .expect("first frame")
                .fixed_steps,
            0
        );
        input.begin_frame();
        assert_eq!(
            runtime
                .advance(1.0 / 120.0, input, &mut game)
                .expect("second frame")
                .fixed_steps,
            1
        );
        assert_eq!(game.0, 1);
    }

    #[test]
    fn input_edge_is_not_repeated_during_catch_up_ticks() {
        let scene = Scene::new();
        let mut runtime = RuntimeSession::default();
        runtime.play(&scene).expect("play");
        let mut game = CountPresses(0);
        let mut input = InputState::default();
        input.set_key(Key::Space, true);

        runtime
            .advance(1.0 / 30.0, input, &mut game)
            .expect("advance");
        assert_eq!(game.0, 1);
    }

    #[test]
    fn input_tracks_edges_and_held_state() {
        let mut input = InputState::default();
        input.set_key(Key::Space, true);
        assert!(input.is_down(Key::Space));
        assert!(input.just_pressed(Key::Space));
        input.begin_frame();
        assert!(input.is_down(Key::Space));
        assert!(!input.just_pressed(Key::Space));
        input.set_key(Key::Space, false);
        assert!(!input.is_down(Key::Space));
        assert!(input.just_released(Key::Space));
    }
}
