//! Native window, WGPU presentation and editor workspace foundation.

pub mod layout;

use std::sync::Arc;

use winit::{
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

use krust_render::{FrameSize, Renderer, WgpuRenderer};
use krust_runtime::{InputState, Key};

/// Starts the native editor window, presents WGPU frames and forwards keyboard state.
pub fn run_window() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Krust Engine 2D")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0))
            .build(&event_loop)?,
    );
    let instance = wgpu::Instance::default();
    let surface = instance.create_surface(window.clone())?;
    let physical_size = window.inner_size();
    let initial_size = FrameSize {
        width: physical_size.width.max(1),
        height: physical_size.height.max(1),
    };
    let mut renderer = pollster::block_on(WgpuRenderer::new_for_surface(
        instance,
        surface,
        initial_size,
    ))?;
    let mut input = InputState::default();
    window.request_redraw();

    event_loop.run(move |event, target| {
        target.set_control_flow(ControlFlow::Wait);

        match event {
            Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
                WindowEvent::CloseRequested => target.exit(),
                WindowEvent::Resized(size) => {
                    if size.width > 0 && size.height > 0 {
                        window.request_redraw();
                    }
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if let Some(key) = map_key(code) {
                            input.set_key(key, event.state == ElementState::Pressed);
                        }
                        if code == KeyCode::Escape && event.state == ElementState::Pressed {
                            target.exit();
                        } else {
                            window.request_redraw();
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
                WindowEvent::RedrawRequested => {
                    let size = window.inner_size();
                    if size.width > 0 && size.height > 0 {
                        let frame_size = FrameSize {
                            width: size.width,
                            height: size.height,
                        };
                        let result = renderer
                            .begin_frame(frame_size)
                            .and_then(|()| renderer.submit(&[]))
                            .and_then(|()| renderer.end_frame());
                        if let Err(error) = result {
                            eprintln!("Krust renderer error: {error}");
                            target.exit();
                        }
                    }
                }
                _ => {}
            },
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
