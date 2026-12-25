//! Headless movement example for the runtime API.

use krust_core::{EntityId, Scene};
use krust_runtime::{GameLogic, InputState, Key, RuntimeSession};

struct ExampleGame;

impl GameLogic for ExampleGame {
    fn fixed_update(&mut self, scene: &mut Scene, input: InputState, delta_seconds: f32) {
        let direction = (input.is_down(Key::Right) as i8 - input.is_down(Key::Left) as i8) as f32;
        if let Some(player) = scene.entity_mut(EntityId(1)) {
            player.transform.position.x += direction * 120.0 * delta_seconds;
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut scene = Scene::new();
    scene.create_entity("Player");

    let mut runtime = RuntimeSession::default();
    runtime.play(&scene)?;
    let mut input = InputState::default();
    input.set_key(Key::Right, true);

    for _ in 0..60 {
        runtime.advance(1.0 / 60.0, input, &mut ExampleGame)?;
    }

    let player = runtime
        .scene()
        .and_then(|scene| scene.entity(EntityId(1)))
        .ok_or("missing player")?;
    println!(
        "Player position after one second: {:?}",
        player.transform.position
    );
    runtime.stop();
    Ok(())
}
