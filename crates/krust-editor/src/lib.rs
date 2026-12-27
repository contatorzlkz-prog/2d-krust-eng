//! Native editor window, WGPU scene viewport and dockable egui interface.

pub mod layout;

use std::{
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use krust_core::{EntityId, SceneCommand};
use krust_ipc::{EditorRequest, EditorResponse, RequestEnvelope, SceneMutation};
use krust_math::Vec2;
use krust_render::{Camera2D, CapturedFrame, FrameSize, Renderer, WgpuRenderer};
use krust_runtime::{build_scene_batches, GameLogic, InputState, Key};
use winit::{
    event::{ElementState, Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

use crate::layout::{EditorDocument, EditorLayout};

/// Opens the native editor. The edit scene and Play runtime remain isolated.
pub fn run_window() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<EditorUserEvent>::with_user_event().build()?;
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

    let proxy = event_loop.create_proxy();
    start_ipc_server(proxy)?;

    let egui_context = egui::Context::default();
    configure_theme(&egui_context);
    let mut egui_state = egui_winit::State::new(
        egui_context.clone(),
        egui::ViewportId::ROOT,
        window.as_ref(),
        Some(window.scale_factor() as f32),
        None,
    );
    let mut egui_renderer =
        egui_wgpu::Renderer::new(renderer.device(), renderer.output_format(), None, 1);
    let mut layout = EditorLayout::new();
    let mut document = EditorDocument::default();
    let mut input = InputState::default();
    let mut last_frame = Instant::now();

    window.request_redraw();

    event_loop.run(move |event, target| {
        target.set_control_flow(if document.runtime.is_running() {
            ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16))
        } else {
            ControlFlow::Wait
        });

        match event {
            Event::UserEvent(EditorUserEvent::Ipc { request, reply }) => {
                let response = match request.request {
                    EditorRequest::CaptureViewport {
                        max_width,
                        max_height,
                    } => capture_viewport_response(&renderer, max_width, max_height),
                    request => handle_ipc_request(&mut document, request),
                };
                let _ = reply.send(response);
                window.request_redraw();
            }
            Event::WindowEvent { window_id, event } if window_id == window.id() => {
                let response = egui_state.on_window_event(&window, &event);
                if response.repaint {
                    window.request_redraw();
                }

                match event {
                    WindowEvent::CloseRequested => {
                        if document.is_dirty() {
                            document.close_confirmation = true;
                            window.request_redraw();
                        } else {
                            target.exit();
                        }
                    }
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
                                if code == KeyCode::Escape && event.state == ElementState::Pressed {
                                    if document.is_dirty() {
                                        document.close_confirmation = true;
                                        window.request_redraw();
                                    } else {
                                        target.exit();
                                    }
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
                            let now = Instant::now();
                            let delta = now.duration_since(last_frame).as_secs_f64();
                            last_frame = now;

                            if document.runtime.is_running() {
                                let mut game = EditorMovement;
                                if let Err(error) =
                                    document.runtime.advance(delta, input, &mut game)
                                {
                                    eprintln!("Krust runtime error: {error}");
                                    document.stop();
                                }
                            }
                            input.begin_frame();

                            let raw_input = egui_state.take_egui_input(&window);
                            let output = egui_context.run(raw_input, |context| {
                                draw_editor(context, &mut layout, &mut document);
                            });
                            if document.should_close {
                                target.exit();
                            }
                            egui_state.handle_platform_output(&window, output.platform_output);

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

                            let scene = document.runtime.scene().unwrap_or(&document.scene);
                            let bindings: Vec<_> = scene
                                .entities()
                                .map(|entity| crate::layout::sprite_binding(entity.id))
                                .collect();
                            let batches = match build_scene_batches(scene, &bindings) {
                                Ok(batches) => batches,
                                Err(error) => {
                                    eprintln!("Krust scene render error: {error}");
                                    Vec::new()
                                }
                            };
                            let camera = camera_for_window(
                                &document,
                                size.width,
                                size.height,
                                window.scale_factor() as f32,
                            );

                            let result = renderer.begin_frame(frame_size).and_then(|()| {
                                renderer.set_camera(camera);
                                renderer.submit(&batches)?;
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
                                            let mut pass = encoder.begin_render_pass(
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
                                                &mut pass,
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
            Event::AboutToWait if document.runtime.is_running() => {
                window.request_redraw();
            }
            Event::AboutToWait => {}
            _ => {}
        }
    })?;

    Ok(())
}

enum EditorUserEvent {
    Ipc {
        request: RequestEnvelope,
        reply: SyncSender<EditorResponse>,
    },
}

fn start_ipc_server(
    proxy: EventLoopProxy<EditorUserEvent>,
) -> Result<(), Box<dyn std::error::Error>> {
    let state_dir = std::env::current_dir()?.join(".krust");
    std::fs::create_dir_all(&state_dir)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let metadata = std::fs::symlink_metadata(&state_dir)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("the .krust IPC state path must be a real directory".into());
        }
        std::fs::set_permissions(&state_dir, std::fs::Permissions::from_mode(0o700))?;
        let socket_path = state_dir.join("editor.sock");
        thread::Builder::new()
            .name("krust-ipc-unix".to_owned())
            .spawn(move || {
                let result = krust_ipc::transport::serve_unix(&socket_path, move |request| {
                    forward_ipc_request(&proxy, request)
                });
                if let Err(error) = result {
                    eprintln!("Krust IPC server stopped: {error}");
                }
            })?;
    }

    #[cfg(windows)]
    {
        thread::Builder::new()
            .name("krust-ipc-windows".to_owned())
            .spawn(move || {
                let result =
                    krust_ipc::transport::serve_named_pipe("krust-editor", move |request| {
                        forward_ipc_request(&proxy, request)
                    });
                if let Err(error) = result {
                    eprintln!("Krust IPC server stopped: {error}");
                }
            })?;
    }

    Ok(())
}

fn forward_ipc_request(
    proxy: &EventLoopProxy<EditorUserEvent>,
    request: RequestEnvelope,
) -> EditorResponse {
    let (reply, response) = sync_channel(1);
    if proxy
        .send_event(EditorUserEvent::Ipc { request, reply })
        .is_err()
    {
        return ipc_error("editor_unavailable", "editor event loop is unavailable");
    }
    response.recv().unwrap_or_else(|_| {
        ipc_error(
            "editor_unavailable",
            "editor did not answer the IPC request",
        )
    })
}

fn handle_ipc_request(document: &mut EditorDocument, request: EditorRequest) -> EditorResponse {
    match request {
        EditorRequest::GetStatus => EditorResponse::Status {
            is_running: document.runtime.is_running(),
            entity_count: document.scene.len(),
            can_undo: document.history.can_undo(),
            can_redo: document.history.can_redo(),
            is_dirty: document.is_dirty(),
            scene_path: document
                .scene_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
        },
        EditorRequest::SaveScene => match document.save_scene() {
            Ok(()) => EditorResponse::Applied,
            Err(error) => ipc_error("save_failed", &error),
        },
        EditorRequest::ApplyMutation { mutation } => {
            let command = match mutation {
                SceneMutation::CreateEntity { name } => SceneCommand::CreateEntity { name },
                SceneMutation::DeleteEntity { id } => SceneCommand::DeleteEntity { id },
                SceneMutation::SetName { id, name } => SceneCommand::SetName { id, name },
                SceneMutation::SetTransform { id, transform } => {
                    SceneCommand::SetTransform { id, transform }
                }
            };
            let created = matches!(&command, SceneCommand::CreateEntity { .. });
            let deleted = match &command {
                SceneCommand::DeleteEntity { id } => Some(*id),
                _ => None,
            };
            match document.history.execute(&mut document.scene, command) {
                Ok(()) => {
                    if created {
                        document.selected =
                            document.scene.entities().last().map(|entity| entity.id);
                    } else if deleted == document.selected {
                        document.selected = None;
                    }
                    document.mark_dirty();
                    EditorResponse::Applied
                }
                Err(error) => ipc_error("mutation_rejected", &error.to_string()),
            }
        }
        EditorRequest::Undo => {
            let changed = document.history.can_undo();
            document.undo();
            EditorResponse::HistoryChanged { changed }
        }
        EditorRequest::Redo => {
            let changed = document.history.can_redo();
            document.redo();
            EditorResponse::HistoryChanged { changed }
        }
        EditorRequest::Play => match document.play() {
            Ok(()) => EditorResponse::Applied,
            Err(error) => ipc_error("runtime_start_failed", &error.to_string()),
        },
        EditorRequest::Stop => {
            document.stop();
            EditorResponse::Applied
        }
        EditorRequest::CreateCheckpoint => match document.create_checkpoint() {
            Ok(checkpoint_id) => EditorResponse::CheckpointCreated { checkpoint_id },
            Err(error) => ipc_error("checkpoint_failed", &error),
        },
        EditorRequest::RestoreCheckpoint { checkpoint_id } => {
            if document.restore_checkpoint(&checkpoint_id) {
                EditorResponse::CheckpointRestored
            } else {
                ipc_error(
                    "checkpoint_not_found",
                    "checkpoint does not exist or has expired",
                )
            }
        }
        EditorRequest::CaptureViewport { .. } => ipc_error(
            "not_implemented",
            "viewport capture is not available through IPC yet",
        ),
    }
}

const MAX_IPC_CAPTURE_DIMENSION: u32 = 512;

fn capture_viewport_response(
    renderer: &WgpuRenderer,
    max_width: u32,
    max_height: u32,
) -> EditorResponse {
    let frame = match renderer.capture_rgba8() {
        Ok(frame) => frame,
        Err(error) => return ipc_error("capture_failed", &error.to_string()),
    };
    resize_capture_frame(
        frame,
        max_width.min(MAX_IPC_CAPTURE_DIMENSION),
        max_height.min(MAX_IPC_CAPTURE_DIMENSION),
    )
}

fn resize_capture_frame(frame: CapturedFrame, max_width: u32, max_height: u32) -> EditorResponse {
    if max_width == 0 || max_height == 0 {
        return ipc_error("invalid_dimensions", "capture dimensions must be positive");
    }
    let expected_bytes = frame.size.width as usize * frame.size.height as usize * 4;
    if frame.size.width == 0 || frame.size.height == 0 || frame.pixels.len() != expected_bytes {
        return ipc_error(
            "capture_failed",
            "captured frame has invalid dimensions or byte length",
        );
    }
    let scale = (max_width as f32 / frame.size.width as f32)
        .min(max_height as f32 / frame.size.height as f32)
        .min(1.0);
    let width = ((frame.size.width as f32 * scale).floor() as u32).max(1);
    let height = ((frame.size.height as f32 * scale).floor() as u32).max(1);
    let mut rgba8 = vec![0; width as usize * height as usize * 4];
    for y in 0..height {
        let source_y = (y as u64 * u64::from(frame.size.height) / u64::from(height)) as usize;
        for x in 0..width {
            let source_x = (x as u64 * u64::from(frame.size.width) / u64::from(width)) as usize;
            let source = (source_y * frame.size.width as usize + source_x) * 4;
            let target = (y as usize * width as usize + x as usize) * 4;
            rgba8[target..target + 4].copy_from_slice(&frame.pixels[source..source + 4]);
        }
    }
    EditorResponse::ViewportCaptured {
        width,
        height,
        rgba8,
    }
}

#[cfg(test)]
mod viewport_capture_tests {
    use super::*;

    #[test]
    fn capture_downsampling_preserves_aspect_ratio_and_rgba_pixels() {
        let frame = CapturedFrame {
            size: FrameSize {
                width: 4,
                height: 2,
            },
            pixels: (0..8).flat_map(|value| [value, 0, 0, 255]).collect(),
        };
        let response = resize_capture_frame(frame, 2, 2);
        assert_eq!(
            response,
            EditorResponse::ViewportCaptured {
                width: 2,
                height: 1,
                rgba8: vec![0, 0, 0, 255, 2, 0, 0, 255],
            }
        );
    }

    #[test]
    fn capture_downsampling_never_upscales_and_rejects_bad_frames() {
        let frame = CapturedFrame {
            size: FrameSize {
                width: 1,
                height: 1,
            },
            pixels: vec![10, 20, 30, 255],
        };
        assert_eq!(
            resize_capture_frame(frame, 512, 512),
            EditorResponse::ViewportCaptured {
                width: 1,
                height: 1,
                rgba8: vec![10, 20, 30, 255],
            }
        );
        let invalid = CapturedFrame {
            size: FrameSize {
                width: 2,
                height: 2,
            },
            pixels: vec![0; 4],
        };
        assert!(matches!(
            resize_capture_frame(invalid, 512, 512),
            EditorResponse::Error { code, .. } if code == "capture_failed"
        ));
    }
}

fn ipc_error(code: &str, message: &str) -> EditorResponse {
    EditorResponse::Error {
        code: code.to_owned(),
        message: message.to_owned(),
    }
}

struct EditorMovement;

impl GameLogic for EditorMovement {
    fn fixed_update(
        &mut self,
        scene: &mut krust_core::Scene,
        input: InputState,
        delta_seconds: f32,
    ) {
        let Some(entity) = scene.entity_mut(EntityId(1)) else {
            return;
        };
        let speed = 180.0 * delta_seconds;
        if input.is_down(Key::Left) {
            entity.transform.position.x -= speed;
        }
        if input.is_down(Key::Right) {
            entity.transform.position.x += speed;
        }
        if input.is_down(Key::Up) {
            entity.transform.position.y -= speed;
        }
        if input.is_down(Key::Down) {
            entity.transform.position.y += speed;
        }
    }
}

fn camera_for_window(
    document: &EditorDocument,
    width: u32,
    height: u32,
    pixels_per_point: f32,
) -> Camera2D {
    let zoom = document.camera_zoom.max(0.01);
    let full_center = Vec2::new(width as f32 * 0.5, height as f32 * 0.5);
    let viewport_center = document
        .viewport_rect
        .map(|rect| {
            Vec2::new(
                rect.center().x * pixels_per_point,
                rect.center().y * pixels_per_point,
            )
        })
        .unwrap_or(full_center);
    let offset = Vec2::new(
        (full_center.x - viewport_center.x) / zoom,
        (full_center.y - viewport_center.y) / zoom,
    );
    Camera2D {
        position: document.camera_position + offset,
        zoom: Vec2::new(zoom, zoom),
        viewport: Vec2::new(width as f32, height as f32),
    }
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

fn draw_editor(context: &egui::Context, layout: &mut EditorLayout, document: &mut EditorDocument) {
    if document.project.is_none() {
        let mut open_requested = false;
        let mut create_requested = false;
        egui::CentralPanel::default().show(context, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(100.0);
                ui.heading("Krust Engine 2D");
                ui.label("Crie um projeto ou abra um projeto existente.");
                ui.add_space(20.0);
                ui.label("Pasta do projeto");
                ui.add(
                    egui::TextEdit::singleline(&mut document.project_path_input)
                        .desired_width(360.0)
                        .hint_text("C:/Games/MeuJogo"),
                );
                ui.add_space(8.0);
                ui.label("Nome do projeto");
                ui.add(
                    egui::TextEdit::singleline(&mut document.project_name_input)
                        .desired_width(360.0),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    open_requested = ui.button("Abrir projeto").clicked();
                    create_requested = ui.button("Criar projeto").clicked();
                });
                if let Some(error) = &document.project_error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
            });
        });
        if open_requested {
            match EditorDocument::open_project(document.project_path_input.trim()) {
                Ok(opened) => *document = opened,
                Err(error) => document.project_error = Some(error),
            }
        } else if create_requested {
            match EditorDocument::create_project(
                document.project_path_input.trim(),
                document.project_name_input.trim(),
            ) {
                Ok(created) => *document = created,
                Err(error) => document.project_error = Some(error),
            }
        }
        return;
    }

    let mut save_as_path = None;
    let mut open_scene_path = None;
    let mut open_project_path = None;
    egui::TopBottomPanel::top("krust_editor_toolbar")
        .exact_height(40.0)
        .show(context, |ui| {
            ui.horizontal_centered(|ui| {
                ui.strong("KRUST");
                ui.separator();
                ui.label("2D EDITOR");
                ui.separator();
                ui.label(
                    document
                        .scene_path
                        .as_ref()
                        .and_then(|path| path.file_name())
                        .and_then(|name| name.to_str())
                        .unwrap_or("Cena sem título"),
                );
                ui.menu_button("Arquivo", |ui| {
                    ui.label("Abrir projeto — caminho da pasta");
                    ui.text_edit_singleline(&mut document.project_path_input);
                    if ui.button("Abrir outro projeto").clicked() {
                        open_project_path = Some(std::path::PathBuf::from(
                            document.project_path_input.trim(),
                        ));
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label("Salvar como — caminho relativo ao projeto");
                    ui.text_edit_singleline(&mut document.save_as_path);
                    if ui.button("Salvar como...").clicked() {
                        save_as_path = Some(std::path::PathBuf::from(
                            document.save_as_path.trim(),
                        ));
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label("Abrir cena — caminho relativo ao projeto");
                    ui.text_edit_singleline(&mut document.open_scene_path);
                    if ui.button("Abrir cena").clicked() {
                        open_scene_path = Some(std::path::PathBuf::from(
                            document.open_scene_path.trim(),
                        ));
                        ui.close_menu();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(document.scene_path.is_some(), egui::Button::new("Salvar"))
                        .clicked()
                    {
                        if let Err(error) = document.save_scene() {
                            document.project_error = Some(error);
                        }
                    }
                    ui.label(if document.is_dirty() {
                        "● Não salvo"
                    } else {
                        "Salvo"
                    });
                    if ui
                        .add_enabled(document.history.can_redo(), egui::Button::new("Redo"))
                        .clicked()
                    {
                        document.redo();
                    }
                    if ui
                        .add_enabled(document.history.can_undo(), egui::Button::new("Undo"))
                        .clicked()
                    {
                        document.undo();
                    }
                    ui.separator();
                    if document.runtime.is_running() {
                        if ui.button("Stop").clicked() {
                            document.stop();
                        }
                    } else if ui.button("Play").clicked() {
                        if let Err(error) = document.play() {
                            document.project_error = Some(error.to_string());
                        }
                    }
                    ui.separator();
                    ui.label(if document.runtime.is_running() {
                        "EM EXECUÇÃO"
                    } else {
                        "EDIÇÃO"
                    });
                });
            });
        });

    if let Some(path) = save_as_path {
        if path.as_os_str().is_empty() {
            document.project_error = Some("informe um caminho relativo .kscene".to_owned());
        } else if document
            .project
            .as_ref()
            .is_some_and(|project| project.root().join(&path).exists())
        {
            document.pending_save_as_path = Some(path);
            document.overwrite_confirmation = true;
        } else if let Err(error) = document.save_scene_as(&path) {
            document.project_error = Some(error);
        }
    }

    if let Some(path) = open_project_path {
        if path.as_os_str().is_empty() {
            document.project_error = Some("informe a pasta do projeto".to_owned());
        } else if document.is_dirty() {
            document.pending_project_path = Some(path);
            document.project_switch_confirmation = true;
        } else {
            match EditorDocument::open_project(&path) {
                Ok(opened) => *document = opened,
                Err(error) => document.project_error = Some(error),
            }
        }
    }

    if let Some(path) = open_scene_path {
        if document.is_dirty() {
            document.pending_scene_path = Some(path);
            document.scene_switch_confirmation = true;
        } else if let Err(error) = document.open_scene(&path) {
            document.project_error = Some(error);
        }
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::none())
        .show(context, |ui| layout.show(ui, document));

    if document.project_switch_confirmation {
        egui::Window::new("Alterações não salvas")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                ui.label("Salve ou descarte as alterações antes de trocar de projeto.");
                ui.horizontal(|ui| {
                    if ui.button("Salvar e abrir").clicked() {
                        match document.save_scene() {
                            Ok(()) => {
                                if let Some(path) = document.pending_project_path.take() {
                                    match EditorDocument::open_project(path) {
                                        Ok(opened) => *document = opened,
                                        Err(error) => document.project_error = Some(error),
                                    }
                                }
                                document.project_switch_confirmation = false;
                            }
                            Err(error) => document.project_error = Some(error),
                        }
                    }
                    if ui.button("Descartar e abrir").clicked() {
                        if let Some(path) = document.pending_project_path.take() {
                            match EditorDocument::open_project(path) {
                                Ok(opened) => *document = opened,
                                Err(error) => document.project_error = Some(error),
                            }
                        }
                        document.project_switch_confirmation = false;
                    }
                    if ui.button("Cancelar").clicked() {
                        document.pending_project_path = None;
                        document.project_switch_confirmation = false;
                    }
                });
            });
    }

    if document.overwrite_confirmation {
        egui::Window::new("Confirmar sobrescrita")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                ui.label("O arquivo já existe. Deseja substituí-lo?");
                ui.horizontal(|ui| {
                    if ui.button("Sobrescrever").clicked() {
                        if let Some(path) = document.pending_save_as_path.take() {
                            match document.save_scene_as(path) {
                                Ok(()) => document.overwrite_confirmation = false,
                                Err(error) => document.project_error = Some(error),
                            }
                        } else {
                            document.overwrite_confirmation = false;
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        document.pending_save_as_path = None;
                        document.overwrite_confirmation = false;
                    }
                });
            });
    }

    if document.scene_switch_confirmation {
        egui::Window::new("Alterações não salvas")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                ui.label("Salve ou descarte as alterações antes de abrir outra cena.");
                ui.horizontal(|ui| {
                    if ui.button("Salvar e abrir").clicked() {
                        match document.save_scene() {
                            Ok(()) => {
                                if let Some(path) = document.pending_scene_path.take() {
                                    if let Err(error) = document.open_scene(path) {
                                        document.project_error = Some(error);
                                    }
                                }
                                document.scene_switch_confirmation = false;
                            }
                            Err(error) => document.project_error = Some(error),
                        }
                    }
                    if ui.button("Descartar e abrir").clicked() {
                        if let Some(path) = document.pending_scene_path.take() {
                            if let Err(error) = document.open_scene(path) {
                                document.project_error = Some(error);
                            }
                        }
                        document.scene_switch_confirmation = false;
                    }
                    if ui.button("Cancelar").clicked() {
                        document.pending_scene_path = None;
                        document.scene_switch_confirmation = false;
                    }
                });
            });
    }

    if document.close_confirmation {
        egui::Window::new("Alterações não salvas")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                ui.label("Há alterações que ainda não foram salvas.");
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            document.scene_path.is_some(),
                            egui::Button::new("Salvar e sair"),
                        )
                        .clicked()
                    {
                        match document.save_scene() {
                            Ok(()) => document.should_close = true,
                            Err(error) => document.project_error = Some(error),
                        }
                    }
                    if ui.button("Descartar e sair").clicked() {
                        document.should_close = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        document.close_confirmation = false;
                    }
                });
            });
    }
    if let Some(error) = &document.project_error {
        egui::Area::new("krust_project_error")
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -12.0))
            .show(context, |ui| {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            });
    }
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
    use std::fs;

    #[test]
    fn project_document_tracks_dirty_state_and_saves() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "krust-editor-project-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _project =
            krust_project::ProjectRoot::create(&path, "Editor test").expect("create project");
        let mut document = EditorDocument::open_project(&path).expect("open project");
        assert!(!document.is_dirty());
        document.create_entity();
        assert!(document.is_dirty());
        document.save_scene().expect("save scene");
        assert!(!document.is_dirty());
        document.undo();
        assert!(document.is_dirty());
        document.save_scene().expect("save after undo");
        assert!(!document.is_dirty());
        document.play().expect("play");
        document.stop();
        assert!(!document.is_dirty());
        fs::remove_dir_all(path).expect("remove project");
    }

    #[test]
    fn ipc_save_persists_the_associated_scene_without_accepting_a_path() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "krust-editor-ipc-save-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _project =
            krust_project::ProjectRoot::create(&path, "IPC save").expect("create project");
        let mut document = EditorDocument::open_project(&path).expect("open project");
        let mutation = handle_ipc_request(
            &mut document,
            EditorRequest::ApplyMutation {
                mutation: SceneMutation::CreateEntity {
                    name: "Saved by MCP".to_owned(),
                },
            },
        );
        assert_eq!(mutation, EditorResponse::Applied);
        assert!(document.is_dirty());
        assert_eq!(
            handle_ipc_request(&mut document, EditorRequest::SaveScene),
            EditorResponse::Applied
        );
        assert!(!document.is_dirty());
        let project = krust_project::ProjectRoot::open(&path).expect("reopen project");
        assert_eq!(
            project
                .load_scene("scenes/main.kscene")
                .expect("load saved scene")
                .len(),
            2
        );
        fs::remove_dir_all(path).expect("remove project");
    }

    #[test]
    fn save_as_and_open_scene_preserve_document_integrity() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "krust-editor-scenes-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _project = krust_project::ProjectRoot::create(&path, "Scene workflow")
            .expect("create project");
        let mut document = EditorDocument::open_project(&path).expect("open project");
        document.create_entity();
        assert!(document.is_dirty());
        document
            .save_scene_as("scenes/alternate.kscene")
            .expect("save scene as");
        assert!(!document.is_dirty());
        assert_eq!(
            document.scene_path.as_deref(),
            Some(std::path::Path::new("scenes/alternate.kscene"))
        );

        document.create_entity();
        assert_eq!(document.scene.len(), 2);
        document
            .open_scene("scenes/alternate.kscene")
            .expect("open secondary scene");
        assert_eq!(document.scene.len(), 1);
        assert!(!document.is_dirty());
        assert!(!document.history.can_undo());
        assert!(document.open_scene("../outside.kscene").is_err());
        assert_eq!(document.scene.len(), 1);
        fs::remove_dir_all(path).expect("remove project");
    }

    #[test]
    fn maps_keyboard_keys_to_runtime_input() {
        assert_eq!(map_key(KeyCode::ArrowLeft), Some(Key::Left));
        assert_eq!(map_key(KeyCode::KeyD), Some(Key::Right));
        assert_eq!(map_key(KeyCode::Space), Some(Key::Space));
        assert_eq!(map_key(KeyCode::Enter), None);
    }

    #[test]
    fn ipc_mutations_share_editor_history() {
        let mut document = EditorDocument::default();
        let response = handle_ipc_request(
            &mut document,
            EditorRequest::ApplyMutation {
                mutation: SceneMutation::CreateEntity {
                    name: "From MCP".to_owned(),
                },
            },
        );
        assert!(matches!(response, EditorResponse::Applied));
        assert_eq!(document.scene.len(), 2);
        let response = handle_ipc_request(&mut document, EditorRequest::Undo);
        assert_eq!(response, EditorResponse::HistoryChanged { changed: true });
        assert_eq!(document.scene.len(), 1);
    }

    #[test]
    fn ipc_checkpoint_can_restore_scene_and_history_snapshot() {
        let mut document = EditorDocument::default();
        let checkpoint_id = match handle_ipc_request(&mut document, EditorRequest::CreateCheckpoint)
        {
            EditorResponse::CheckpointCreated { checkpoint_id } => checkpoint_id,
            response => panic!("unexpected checkpoint response: {response:?}"),
        };
        let _ = handle_ipc_request(
            &mut document,
            EditorRequest::ApplyMutation {
                mutation: SceneMutation::CreateEntity {
                    name: "After checkpoint".to_owned(),
                },
            },
        );
        assert_eq!(document.scene.len(), 2);
        assert_eq!(
            handle_ipc_request(
                &mut document,
                EditorRequest::RestoreCheckpoint {
                    checkpoint_id: checkpoint_id.clone(),
                },
            ),
            EditorResponse::CheckpointRestored
        );
        assert_eq!(document.scene.len(), 1);
        assert!(!document.history.can_undo());
        assert!(matches!(
            handle_ipc_request(
                &mut document,
                EditorRequest::RestoreCheckpoint {
                    checkpoint_id: "missing".to_owned(),
                },
            ),
            EditorResponse::Error { code, .. } if code == "checkpoint_not_found"
        ));
    }

    #[test]
    fn ipc_rejects_invalid_transform_without_changing_scene() {
        let mut document = EditorDocument::default();
        let response = handle_ipc_request(
            &mut document,
            EditorRequest::ApplyMutation {
                mutation: SceneMutation::SetTransform {
                    id: EntityId(1),
                    transform: krust_core::Transform2 {
                        position: Vec2::new(f32::NAN, 0.0),
                        ..krust_core::Transform2::default()
                    },
                },
            },
        );
        assert!(matches!(
            response,
            EditorResponse::Error { code, .. } if code == "mutation_rejected"
        ));
        assert_eq!(
            document
                .scene
                .entity(EntityId(1))
                .expect("default sprite")
                .transform,
            krust_core::Transform2::default()
        );
    }

    #[test]
    fn camera_centers_world_origin_in_the_viewport() {
        let document = EditorDocument {
            camera_position: Vec2::new(10.0, 20.0),
            viewport_rect: Some(egui::Rect::from_min_size(
                egui::pos2(100.0, 50.0),
                egui::vec2(600.0, 400.0),
            )),
            ..EditorDocument::default()
        };
        let camera = camera_for_window(&document, 1000, 700, 1.0);
        let screen = camera.world_to_screen(document.camera_position);
        assert!((screen.x - 400.0).abs() < 1e-5);
        assert!((screen.y - 250.0).abs() < 1e-5);
    }
}
