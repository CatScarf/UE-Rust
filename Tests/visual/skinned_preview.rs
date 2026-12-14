use rhi::{FRHIMeshPreview, FSimpleElementVertex};
use slate_core::{FSlateWindowElementList, Rect};

/// Verify depth order, overlay clipping and release of a posed mesh on a real backbuffer.
pub fn run(shaders: &render_core::shader::FShaderMap) -> Result<(), String> {
    let device = d3d12_rhi::FD3D12DynamicRHI::offscreen((32, 24), shaders)
        .map_err(|e| format!("Mesh device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(device));
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    let world = ue_engine::UWorld::default();
    let mut vertices = Vec::new();
    for (z, color) in [(0.8, [255; 4]), (0.2, [0, 0, 0, 255])] {
        for [x, y] in [[-1., -1.], [-1., 1.], [1., -1.], [1., 1.]] {
            vertices.push(FSimpleElementVertex {
                position: [x, y, z],
                uv: [0.; 2],
                color,
                id: [0; 4],
            });
        }
    }
    let vertices: std::sync::Arc<[_]> = vertices.into();
    let indices: std::sync::Arc<[u32]> = [0, 1, 2, 1, 3, 2, 4, 5, 6, 5, 7, 6].into();
    let mut blockers = vertices[..4].to_vec();
    for v in &mut blockers {
        v.position[0] = v.position[0] * 0.5 - 0.5;
        v.position[2] = 0.95;
    }
    let depth = rhi::FRHIMeshDepth {
        stationary: Some(rhi::FRHIDepthStream {
            vertices: blockers.into(),
            indices: indices[..6].into(),
        }),
        moving: None,
        transform: std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1. } else { 0. })),
    };
    let sections: std::sync::Arc<[_]> = [73u8, 153, 219]
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let pixel = [value, value, value, 255];
            rhi::FRHIMeshSection {
                particle: None,
                blend: rhi::ERHIMeshBlend::Opaque,
                first: [0, 3, 6][i],
                count: if i == 2 { 6 } else { 3 },
                texture: Some(std::sync::Arc::new(rhi::FRHIMeshTexture {
                    extent: [2, 2],
                    levels: vec![pixel.repeat(4), pixel.to_vec()],
                })),
            }
        })
        .collect();
    for (frame, (enabled, occluded, textured)) in [
        (true, false, false),
        (true, false, true),
        (true, true, true),
        (true, true, true),
        (true, false, true),
        (false, false, false),
    ]
    .into_iter()
    .enumerate()
    {
        let reduced = frame == 3;
        let mut list = FSlateWindowElementList::new(32, 24);
        list.fill(list.bounds, 0x181818);
        list.fill(Rect::new(4, 4, 28, 20), 0x303030);
        list.fill(Rect::new(16, 8, 30, 14), 0x909090);
        let request = enabled.then(|| FRHIMeshPreview {
            sections: if reduced {
                sections[..2]
                    .iter()
                    .map(|s| rhi::FRHIMeshSection {
                        particle: None,
                        blend: s.blend,
                        first: s.first,
                        count: s.count,
                        texture: s.texture.clone(),
                    })
                    .collect()
            } else if textured {
                sections.clone()
            } else {
                Default::default()
            },
            scene_depth: occluded.then(|| depth.clone()),
            rect: [4, 4, 28, 20],
            regions: Vec::new(),
            vertices: if reduced {
                vertices[..4].into()
            } else {
                vertices.clone()
            },
            indices: if reduced {
                [1, 3, 2, 0, 1, 2].into()
            } else {
                indices.clone()
            },
            transform: std::array::from_fn(|i| {
                std::array::from_fn(|j| if i == j { 1. } else { 0. })
            }),
        });
        slate
            .stage_mesh(&list, renderer.backend.as_mut(), request)
            .map_err(|e| format!("Stage test mesh: {e}"))?;
        let ui = slate
            .draw_window(list)
            .map_err(|e| format!("Prepare mesh layers: {e}"))?;
        let out = renderer
            .render_timed(
                &[],
                &world,
                (32, 24),
                ui,
                true,
                &mut renderer::FRenderTimings::default(),
            )
            .map_err(|e| format!("Draw test mesh: {e}"))?
            .ok_or("No mesh capture")?;
        for y in 0..24 {
            for x in 0..32 {
                let offset = (y * 32 + x) * 4;
                let mesh = enabled
                    && (!occluded || x >= 16)
                    && (4..28).contains(&x)
                    && (4..20).contains(&y)
                    && !((16..30).contains(&x) && (8..14).contains(&y));
                let expected = if !mesh {
                    ui[offset]
                } else if !textured {
                    255
                } else if ((2 * (x - 4) + 1) * 16 < (2 * (y - 4) + 1) * 24) != reduced {
                    73
                } else {
                    153
                };
                if out[offset].abs_diff(expected) > 1 {
                    return Err(format!(
                        "Mesh enabled={enabled} at {x},{y}: {} vs {expected}",
                        out[offset]
                    ));
                }
            }
        }
    }
    particle_depth(&mut renderer, &mut slate, &world).map_err(|e| format!("Soft particles: {e}"))
}

/// Verify linear depth separation on opaque, intersecting and unobstructed backbuffer samples.
fn particle_depth(
    renderer: &mut renderer::FSceneRenderer,
    slate: &mut slate_rhi_renderer::FSlateRHIRenderer,
    world: &ue_engine::UWorld,
) -> Result<(), String> {
    let quad = |z: f32| {
        [[-z, -z], [-z, z], [z, -z], [z, z]].map(|[x, y]| FSimpleElementVertex {
            position: [x, y, z],
            uv: [0.5; 2],
            color: [255; 4],
            id: [0; 4],
        })
    };
    let projection = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 0., 1.],
        [0., 0., 1., 0.],
    ];
    let texture = std::sync::Arc::new(rhi::FRHIMeshTexture {
        extent: [1, 1],
        levels: vec![vec![255; 4]],
    });
    let indices: std::sync::Arc<[u32]> = [0, 1, 2, 1, 3, 2].into();
    let mut samples = Vec::new();
    let atlas = std::sync::Arc::new(rhi::FRHIMeshTexture {
        extent: [2, 2],
        levels: vec![vec![
            0, 0, 0, 255, 64, 64, 64, 255, 192, 192, 192, 255, 255, 255, 255, 255,
        ]],
    });
    let cube = std::sync::Arc::new(rhi::FRHIMeshTexture {
        extent: [2, 2],
        levels: (1..=6)
            .flat_map(|face| [vec![32 * face; 16], vec![32 * face; 4]])
            .collect(),
    });
    for (pass, (depth, translucent, image)) in [
        (3., false, None),
        (4., false, None),
        (5., false, None),
        (6., false, None),
        (5., true, None),
        (6., true, Some(0.5)),
        (6., true, Some(1.5)),
        (6., true, Some(3.)),
        (5., true, Some(1.5)),
        (6., true, Some(1.5)),
        (6., true, Some(1.5)),
        (6., true, Some(1.5)),
    ]
    .into_iter()
    .chain(std::iter::repeat_n((6., true, Some(0.)), 6))
    .enumerate()
    {
        let mut vertices = quad(4.);
        if let Some(index) = image {
            let data = FSimpleElementVertex::sub_uv([2, 2], index)
                .map_err(|e| format!("Atlas key: {e}"))?;
            let cell = index as u32;
            for v in &mut vertices {
                v.id = data;
                v.uv = [cell % 2, cell / 2].map(|n| (n as f32 + 0.5) * 0.5);
            }
        }
        let particle = match pass {
            9 | 10 => Some(rhi::FRHIParticleMaterial {
                auxiliary: vec![texture.clone()],
                cube: None,
                refractive: false,
                constants: vec![
                    [6., 0., 1., 1.],
                    [6., 0., 0., 0.],
                    [39., 0., 0., 0.],
                    [11., 0., 0., 0.],
                    [11., 0., 1., 1.],
                    [38., 0., 0., 0.],
                    [6., 1., 2., 0.],
                    [6., 4., 3., 0.],
                    [if pass == 9 { 0.5 } else { 0.75 }, 0., 0., 0.],
                ],
            }),
            11 => Some(rhi::FRHIParticleMaterial {
                auxiliary: vec![],
                cube: None,
                refractive: true,
                constants: vec![
                    [3., 0., 0., 300.],
                    [0., 1., 2., 3.],
                    [0.; 4],
                    [0., 1., 0., 0.],
                    [38., 0., 0., 0.],
                    [2., 0., 0., 0.],
                ],
            }),
            12..=17 => {
                let face = pass - 12;
                let mut dir = [0.; 3];
                dir[[0, 2, 1][face / 2]] = if face.is_multiple_of(2) { 1. } else { -1. };
                Some(rhi::FRHIParticleMaterial {
                    cube: Some(cube.clone()),
                    auxiliary: vec![],
                    refractive: false,
                    constants: vec![
                        [2., 0., 0., 1.],
                        [2., 0., 0., 0.],
                        [0., dir[0], dir[1], dir[2]],
                        [44., 0., 0., 0.],
                        [0.; 4],
                    ],
                })
            }
            _ => None,
        };
        let section = rhi::FRHIMeshSection {
            particle,
            first: 0,
            count: 6,
            texture: Some(if image.is_some() {
                atlas.clone()
            } else {
                texture.clone()
            }),
            blend: if image.is_some() {
                rhi::ERHIMeshBlend::SubUV {
                    fade: (depth < 6.).then_some(2.),
                    translucent,
                }
            } else {
                rhi::ERHIMeshBlend::DepthFade {
                    distance: 2.,
                    translucent,
                }
            },
        };
        let request = FRHIMeshPreview {
            sections: [section].into(),
            scene_depth: Some(rhi::FRHIMeshDepth {
                stationary: None,
                moving: Some(rhi::FRHIDepthStream {
                    vertices: quad(depth).into(),
                    indices: indices.clone(),
                }),
                transform: projection,
            }),
            rect: [0, 0, 32, 24],
            regions: Vec::new(),
            vertices: vertices.into(),
            indices: indices.clone(),
            transform: projection,
        };
        let mut list = FSlateWindowElementList::new(32, 24);
        list.fill(list.bounds, 0x202020);
        if pass == 11 {
            list.fill(Rect::new(18, 0, 32, 24), 0xb0b0b0);
        }
        slate
            .stage_mesh(&list, renderer.backend.as_mut(), Some(request))
            .map_err(|e| format!("Stage particles: {e}"))?;
        let ui = slate
            .draw_window(list)
            .map_err(|e| format!("Particle background: {e}"))?;
        let pixels = renderer
            .render_timed(
                &[],
                world,
                (32, 24),
                ui,
                true,
                &mut renderer::FRenderTimings::default(),
            )
            .map_err(|e| format!("Particle pass {depth}: {e}"))?
            .ok_or("Missing particle frame")?;
        samples.push(pixels[(12 * 32 + 16) * 4]);
    }
    eprintln!("Particle fade samples {samples:?}");
    if samples
        .iter()
        .zip([
            32, 32, 160, 255, 144, 32, 128, 255, 80, 64, 96, 176, 32, 64, 96, 128, 160, 192,
        ])
        .any(|(a, b)| a.abs_diff(b) > 1)
    {
        return Err(format!("Depth fade response {samples:?}"));
    }
    Ok(())
}
