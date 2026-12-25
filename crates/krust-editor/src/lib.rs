//! Native window, WGPU presentation and dockable egui editor interface.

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

use crate::layout::EditorLayout;

/// Starts the native editor window with a dockable egui workspace.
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

    let egui_context = egui::Context::default();
    configure_theme(&egui_context);
    let mut egui_state = egui_winit::State::new(
        &egui_context,
        egui::ViewportId::ROOT,
        window.as_ref(),
        Some(window.scale_factor() as f32),
        None,
    );
    let mut egui_renderer =
        egui_wgpu::Renderer::new(renderer.device(), renderer.output_format(), None, 1);
    let mut layout = EditorLayout::new();
    let mut input = InputState::default();

    window.request_redraw();

    event_loop.run(move |event, target| {
        target.set_control_flow(ControlFlow::Wait);

        match event {
            Event::WindowEvent { window_id, event } if window_id == window.id() => {
                let response = egui_state.on_window_event(&window, &event);
                if response.repaint {
                    window.request_redraw();
                }

                match event {
                    WindowEvent::CloseRequested => target.exit(),
                    WindowEvent::Resized(size) => {
                        if size.width > 0 && size.height > 0 {
                            window.request_redraw();
                        }
                    }
                    WindowEvent::ScaleFactorChanged { .. } => window.request_redraw(),
                    WindowEvent::KeyboardInput { event, .. } => {
                        if !response.consumed {
                            if let PhysicalKey::Code(code) = event.physical_key {
                                if let Some(key) = map_key(code) {
                                    input.set_key(key, event.state == ElementState::Pressed);
                                }
                                if code == KeyCode::Escape
                                    && event.state == ElementState::Pressed
                                {
                                    target.exit();
                                } else {
                                    window.request_redraw();
                                }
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
                            let raw_input = egui_state.take_egui_input(&window);
                            let output = egui_context.run(raw_input, |context| {
                                draw_editor(context, &mut layout);
                            });
                            egui_state.handle_platform_output(
                                &window,
                                output.platform_output,
                            );

                            let paint_jobs =
                                egui_context.tessellate(output.shapes, output.pixels_per_point);
                            let texture_delta = output.textures_delta;
                            let screen_descriptor = egui_wgpu::ScreenDescriptor {
                                size_in_pixels: [size.width, size.height],
                                pixels_per_point: window.scale_factor() as f32,
                            };
                            let frame_size = FrameSize {
                                width: size.width,
                                height: size.height,
                            };

                            let result = renderer.begin_frame(frame_size).and_then(|()| {
                                renderer.submit(&[])?;
                                renderer.end_frame_with_overlay(
                                    |device, queue, target_view, encoder| {
                                        for (id, delta) in &texture_delta.set {
                                            egui_renderer.update_texture(device, queue, *id, delta);
                                        }

                                        let user_commands = egui_renderer.update_buffers(
                                            device,
                                            queue,
                                            encoder,
                                            &paint_jobs,
                                            &screen_descriptor,
                                        );
                                        {
                                            let mut pass =
                                                encoder.begin_render_pass(
                                                    &wgpu::RenderPassDescriptor {
                                                        label: Some("Krust egui overlay pass"),
                                                        color_attachments: &[Some(
                                                            wgpu::RenderPassColorAttachment {
                                                                view: target_view,
                                                                resolve_target: None,
                                                                ops: wgpu::Operations {
                                                                    load: wgpu::LoadOp::Load,
                                                                    store: wgpu::StoreOp::Store,
                                                                },
                                                            },
                                                        )],
                                                        depth_stencil_attachment: None,
                                                        occlusion_query_set: None,
                                                        timestamp_writes: None,
                                                    },
                                                );
                                            egui_renderer.render(
                                                &mut pass.forget_lifetime(),
                                                &paint_jobs,
                                                &screen_descriptor,
                                            );
                                        }

                                        for id in &texture_delta.free {
                                            egui_renderer.free_texture(id);
                                        }
                                        Ok(user_commands)
                                    },
                                )
                            });

                            if let Err(error) = result {
                                eprintln!("Krust editor render error: {error}");
                                target.exit();
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::AboutToWait => {}
            _ => {}
        }
    })?;

    Ok(())
}

fn configure_theme(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(24, 28, 35);
    visuals.window_fill = egui::Color32::from_rgb(29, 34, 42);
    visuals.extreme_bg_color = egui::Color32::from_rgb(15, 18, 23);
    visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(31, 37, 46);
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(39, 47, 58);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(49, 61, 75);
    visuals.selection.bg_fill = egui::Color32::from_rgb(29, 112, 145);
    context.set_visuals(visuals);
}

fn draw_editor(context: &egui::Context, layout: &mut EditorLayout) {
    egui::TopBottomPanel::top("krust_editor_toolbar")
        .exact_height(38.0)
        .show(context, |ui| {
            ui.horizontal_centered(|ui| {
                ui.strong("KRUST");
                ui.separator();
                ui.label("2D EDITOR");
                ui.separator();
                ui.label("Cena sem título");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add_enabled(false, egui::Button::new("Stop"));
                        ui.add_enabled(false, egui::Button::new("Play"));
                    },
                );
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::none())
        .show(context, |ui| layout.show(ui));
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
