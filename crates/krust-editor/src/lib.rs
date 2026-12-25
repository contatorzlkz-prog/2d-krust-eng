//! Native window and platform-event foundation for the Krust editor.

use winit::{
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

use krust_runtime::{InputState, Key};

/// Starts the native editor window and forwards supported keyboard state.
///
/// This is the M5 platform shell only: rendering, egui panels and project loading
/// are intentionally not part of this first window milestone.
pub fn run_window() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let window = WindowBuilder::new()
        .with_title("Krust Engine 2D")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0))
        .build(&event_loop)?;

    let mut input = InputState::default();

    event_loop.run(move |event, target| {
        target.set_control_flow(ControlFlow::Wait);

        match event {
            Event::WindowEvent { window_id, event } if window_id == window.id() => {
                match event {
                    WindowEvent::CloseRequested => target.exit(),
                    WindowEvent::KeyboardInput { event, .. } => {
                        if let PhysicalKey::Code(code) = event.physical_key {
                            if let Some(key) = map_key(code) {
                                input.set_key(key, event.state == ElementState::Pressed);
                            }
                            if code == KeyCode::Escape && event.state == ElementState::Pressed {
                                target.exit();
                            }
                        }
                    }
                    WindowEvent::Focused(false) => {
                        for key in [
                            Key::Left,
                            Key::Right,
                            Key::Up,
                            Key::Down,
                            Key::Space,
                            Key::Escape,
                        ] {
                            input.set_key(key, false);
                        }
                    }
                    WindowEvent::RedrawRequested => {}
                    _ => {}
                }
            }
            Event::AboutToWait => {}
            _ => {}
        }
    })?;

    Ok(())
}

fn map_key(code: KeyCode) -> Option<Key> {
    match code {
        KeyCode::ArrowLeft | KeyCode::KeyA => Some(Key::Left),
        KeyCode::ArrowRight | KeyCode::KeyD => Some(Key::Right),
        KeyCode::ArrowUp | KeyCode::KeyW => Some(Key::Up),
        KeyCode::ArrowDown | KeyCode::KeyS => Some(Key::Down),
        KeyCode::Space => Some(Key::Space),
        KeyCode::Escape => Some(Key::Escape),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keyboard_keys_to_runtime_input() {
        assert_eq!(map_key(KeyCode::ArrowLeft), Some(Key::Left));
        assert_eq!(map_key(KeyCode::KeyD), Some(Key::Right));
        assert_eq!(map_key(KeyCode::Space), Some(Key::Space));
        assert_eq!(map_key(KeyCode::Enter), None);
    }
}
