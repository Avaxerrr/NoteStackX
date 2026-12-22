//! Manual comparison. Wait for GPU completion on each frame, but keep readback
//! outside the timings. Both paths reuse their full-size render targets.
use super::*;
use iced_renderer::wgpu as iced_wgpu;
use iced_wgpu::wgpu;

// Exercise texture reuse across scale and theme changes outside the timed frames.
fn verify_redraws(w: &mut Window, app: &mut App, size: Size, viewport: &Viewport, original: &[u8]) {
    use std::hash::{DefaultHasher, Hasher};
    let mut frames = DefaultHasher::new();
    frames.write(original);
    for scale in [1.25_f32, 1.5, 2., 1.] {
        app.prefs.dark = scale != 1.;
        let logical = Size::new(size.width / scale, size.height / scale);
        let scaled = Viewport::with_physical_size(viewport.physical_size(), scale);
        send(app, Msg::Resized(logical));
        w.prepare(app, logical);
        let Renderer::Primary(renderer) = &mut w.renderer else {
            unreachable!()
        };
        let frame = renderer.screenshot(&scaled, Color::WHITE);
        assert_eq!(frame.len(), original.len());
        if scale != 1. {
            assert!(frame != original, "Theme change produced a stale frame");
        }
        frames.write(&frame);
    }
    println!("GPU frame fingerprint {:016x}", frames.finish());
}

#[test]
#[ignore = "requires a hardware GPU and a release build"]
fn compare_renderers() {
    let start = Instant::now();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY),
        ..Default::default()
    });
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let adapter = rt
        .block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .unwrap();
    let info = adapter.get_info();
    println!("{} {:?} {:?}", info.name, info.backend, info.device_type);
    assert_ne!(info.device_type, wgpu::DeviceType::Cpu);
    // The offscreen test creates its own device instead of using Iced's window compositor.
    let compact = std::env::var_os("NSX_BENCH_COMPACT").is_some();
    let memory_hints = if compact && info.backend == wgpu::Backend::Vulkan {
        wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: (1 << 20)..(4 << 20),
        }
    } else {
        wgpu::MemoryHints::MemoryUsage
    };
    let (device, queue) = rt
        .block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints,
            ..Default::default()
        }))
        .unwrap();
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let engine = iced_wgpu::Engine::new(
        &adapter,
        device.clone(),
        queue,
        format,
        None,
        iced::advanced::graphics::Shell::headless(),
    );
    println!("GPU setup {:?}", start.elapsed());
    let sizes = std::env::var("NSX_BENCH_SIZES").unwrap_or_else(|_| "1080x720,2560x1440".into());
    for entry in sizes.split(',') {
        let (width, height) = entry.trim().split_once('x').expect("Expected WIDTHxHEIGHT");
        let width: u32 = width.parse().expect("Invalid width");
        let height: u32 = height.parse().expect("Invalid height");
        let max = device.limits().max_texture_dimension_2d;
        assert!(
            (720..=max).contains(&width) && (420..=max).contains(&height),
            "Choose dimensions from the minimum window size to the GPU limit ({max})"
        );

        let size = Size::new(width as f32, height as f32);
        let viewport = Viewport::with_physical_size(Size::new(width, height), 1.);
        let bounds = Rectangle::with_size(size);
        let mut pix = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut mask = tiny_skia::Mask::new(width, height).unwrap();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        for gpu in [false, true] {
            let mut app = boot(None, true);
            app.prefs.dark = false;
            let source = (0..500)
                .map(|i| format!("Line {i} with a speling error. Scroll the document to inspect the next row.\n"))
                .collect::<String>();
            app.prefs.auto_spell = true;
            paste(&mut app, &source);
            app.tab_mut().locate(&source, 0, 0);
            send(&mut app, Msg::Resized(size));
            send(&mut app, Msg::Tick);
            let flagged = source
                .match_indices("speling")
                .map(|(i, s)| Spelling {
                    word: s.into(),
                    range: i..i + s.len(),
                    suggestions: vec![],
                })
                .collect();
            let t = app.tab();
            let result = Msg::Checked(
                t.id,
                t.history.revision,
                app.prefs.spell_language.clone(),
                Ok(flagged),
            );
            send(&mut app, result);
            assert_eq!(app.tab().spelling.len(), 500);
            let mut w = Window::new(&app);
            if gpu {
                w.renderer = Renderer::Primary(iced_wgpu::Renderer::new(
                    engine.clone(),
                    design::ui_font(),
                    iced::Pixels(16.),
                ));
            }
            let mut times = Vec::new();
            for i in 0..68 {
                let start = Instant::now();
                send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 2 }));
                w.prepare(&app, size);
                match &mut w.renderer {
                    Renderer::Primary(r) => {
                        r.present(Some(Color::WHITE), format, &view, &viewport);
                        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                    }
                    Renderer::Secondary(r) => {
                        r.draw(
                            &mut pix.as_mut(),
                            &mut mask,
                            &viewport,
                            &[bounds],
                            Color::WHITE,
                        );
                    }
                }
                if i >= 8 {
                    times.push(start.elapsed().as_micros())
                }
            }
            assert!(app.tab().viewport.get() > 0.);
            assert_eq!(app.tab().source(), source);
            times.sort_unstable();
            println!(
                "{width}x{height} {} median {} us p95 {} us",
                if gpu { "GPU" } else { "CPU" },
                times[30],
                times[56]
            );
            // Verify the actual editor area, not just the chrome or clear color.
            // GPU screenshots are RGBA and tiny-skia's window surface is BGRA.
            w.prepare(&app, size);
            let (pixels, red, blue) = match &mut w.renderer {
                Renderer::Primary(r) => (r.screenshot(&viewport, Color::WHITE), 0, 2),
                Renderer::Secondary(_) => (pix.data().to_vec(), 2, 0),
            };
            let rows = pixels
                .chunks_exact(width as usize * 4)
                .skip(100)
                .take(height as usize - 160)
                .filter(|row| {
                    row.as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[red] > 175 && p[1] < 120 && p[blue] < 120)
                })
                .count();
            assert!(rows > 10, "Missing spelling marks on the scrolling surface");
            if gpu {
                verify_redraws(&mut w, &mut app, size, &viewport, &pixels);
                assert_eq!(app.tab().source(), source);
            }
        }
    }
}
