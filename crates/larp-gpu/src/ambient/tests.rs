use super::*;
use crate::host::transition;
use crate::hostmem::Pool;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC,
};

#[test]
fn tiled_raise_needs_gathered_points_and_enough_pixels() {
    assert!(can_tile_raise([768, 432], 0.0));
    assert!(!can_tile_raise([767, 720], 0.0));
    assert!(!can_tile_raise([1280, 431], 0.0));
    assert!(!can_tile_raise([1280, 720], 1.0));
    for (n, pixels) in POINTS.into_iter().zip([768, 432]) {
        assert!(15.0 * n as f32 / pixels as f32 + 0.501 < 4.0);
    }
    for part in ["RAISE", "RAISE\n#define RAISE_1070"] {
        let source = format!("#define {part}\n{SOURCE}");
        crate::host::compile(&source, s!("raise"), s!("cs_5_1")).unwrap();
    }
}

#[test]
fn gather_groups_cover_the_grid_and_all_cells() {
    assert_eq!(Gather::STANDARD.dispatch(), [20, 12]);
    assert_eq!(Gather::GTX_1070.dispatch(), [5, 15]);
    for layout in [Gather::STANDARD, Gather::GTX_1070] {
        let [x, y] = layout.group;
        assert_eq!(layout.tile % (x * y), 0);
        assert_eq!(CELLS % u64::from(layout.tile), 0);
        assert!(layout.tile * 28 <= 32 * 1024);
        let source = format!("#define {}\n{SOURCE}", layout.defines());
        crate::host::compile(&source, s!("gather"), s!("cs_5_1")).unwrap();
    }
}

#[test]
fn both_reflection_variants_compile() {
    for part in ["REFLECT", "REFLECT\n#define REFLECT_1070"] {
        let source = format!("#define {part}\n{SOURCE}");
        crate::host::compile(&source, s!("reflect_light"), s!("cs_5_1")).unwrap();
    }
}

#[test]
fn radiance_capture_and_mean_variants_compile() {
    for part in ["KEEP", "KEEP\n#define KEEP_1070"] {
        let source = format!("#define {part}\n{SOURCE}");
        crate::host::compile(&source, s!("keep"), s!("cs_5_1")).unwrap();
    }
    for part in ["KEEP", "KEEP\n#define MEAN_1070"] {
        let source = format!("#define {part}\n{SOURCE}");
        crate::host::compile(&source, s!("mean"), s!("cs_5_1")).unwrap();
    }
}

#[test]
#[ignore = "requires a D3D12 device and synthetic ambient light readback"]
fn ambient_points_match_the_standard_shader() {
    const W: u32 = 1280;
    const H: u32 = 720;
    const DST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
    const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    let host = host().unwrap();
    let device = &host.device;
    let passes =
        [false, true].map(|tuned| make(device, tuned, |n| host.uav_buffer(Pool::Bind, n)).unwrap());
    assert!(passes[0].reflect_tiled.is_none());
    let tiled = passes[1].reflect_tiled.as_ref().unwrap();
    assert_eq!(passes[1].reflect_for([400, 225]), tiled);
    assert_eq!(passes[1].reflect_for([399, 360]), &passes[1].reflect);
    assert_eq!(passes[1].reflect_for([640, 224]), &passes[1].reflect);
    assert_eq!(passes[0].gather_groups, [20, 12]);
    assert!(!passes[0].staged_keep && passes[1].staged_keep);
    assert!(!passes[0].staged_mean && passes[1].staged_mean);
    assert!(passes[0].raise_tiled.is_none() && passes[1].raise_tiled.is_some());
    assert_eq!(
        passes[1].gather_groups,
        [5, 15],
        "unexpected shader fallback"
    );
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: W.into(),
        Height: H,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let depth = crate::dlssfg::texture(&desc, DST).unwrap();
    let light = crate::dlssfg::texture(
        &D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..desc
        },
        DST,
    )
    .unwrap();
    let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
    // SAFETY: the descriptors and their textures stay live through readback.
    let stride = unsafe { device.GetDescriptorHandleIncrementSize(kind) } as usize;
    let heap: ID3D12DescriptorHeap = unsafe {
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: 3,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .unwrap();
        device.CreateShaderResourceView(&depth, None, heap.GetCPUDescriptorHandleForHeapStart());
        let mut uav = heap.GetCPUDescriptorHandleForHeapStart();
        uav.ptr += stride;
        device.CreateUnorderedAccessView(&light, None::<&ID3D12Resource>, None, uav);
        heap
    };
    let (image, pixels) = host
        .upload_buffer(Pool::Upload, u64::from(W * H * 4))
        .unwrap();
    let (input, values) = host.upload_buffer(Pool::Upload, CELL_BYTES).unwrap();
    let tex_bytes = u64::from(W * H * 4);
    let (seed, packed) = host.upload_buffer(Pool::Upload, tex_bytes).unwrap();
    // Copy the entire output including guards, all points and cell history.
    let bytes = tex_bytes + POINT_BYTES + CELL_BYTES;
    let reflection_back = host.read_back_buffer(Pool::ReadBack, tex_bytes).unwrap();
    let back = host.read_back_buffer(Pool::ReadBack, bytes).unwrap();
    // SAFETY: the resource references outlive the copy commands.
    let texture = |res: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(res) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: 0,
        },
    };
    let buffer = |res: &ID3D12Resource, format| D3D12_TEXTURE_COPY_LOCATION {
        pResource: unsafe { std::mem::transmute_copy(res) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: W,
                    Height: H,
                    Depth: 1,
                    RowPitch: W * 4,
                },
            },
        },
    };
    for (scene, [w, h]) in [
        [960u32, 544u32],
        [1112, 624],
        [1280, 720],
        [1111, 621],
        [736, 416],
        [848, 480],
        [768, 432],
        [769, 433],
        [800, 450],
        [801, 451],
        [1112, 624],
    ]
    .into_iter()
    .enumerate()
    {
        let [rw, rh] = [w / 2, h.div_ceil(2)];
        // Exercise a smaller image than the supplied resource dimensions
        // on one run so the out-of-tile read path is covered as well.
        let [x, y] = if scene == 10 {
            [rw / 2, rh / 2]
        } else {
            [rw, rh]
        };
        let format = DXGI_FORMAT_R11G11B10_FLOAT;
        let reflection = crate::dlssfg::texture(
            &D3D12_RESOURCE_DESC {
                Width: x.into(),
                Height: y,
                Format: format,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..desc
            },
            DST,
        )
        .unwrap();
        // SAFETY: the previous scene has completed and the heap has three slots.
        unsafe {
            let mut uav = heap.GetCPUDescriptorHandleForHeapStart();
            uav.ptr += stride * 2;
            device.CreateUnorderedAccessView(&reflection, None::<&ID3D12Resource>, None, uav);
        }
        let reflection_buffer = |res: &ID3D12Resource| {
            let mut location = buffer(res, format);
            // Keep the original aligned pitch and compare only actual texels.
            location.Anonymous.PlacedFootprint.Footprint.Width = x;
            location.Anonymous.PlacedFootprint.Footprint.Height = y;
            location
        };
        let init = host.new_list().unwrap();
        // SAFETY: the uploads are fully mapped and any previous run has
        // completed. Row pitch is 5120 bytes. Alternate fresh and warm history.
        unsafe {
            for i in 0..W * H {
                let (x, y) = (i % W, i / W);
                let key = x * 3 + y * 17 + scene as u32 * 917;
                let z = if scene == 4 || scene == 8 || (scene == 9 && y < h / 2) || key % 19 == 0 {
                    0.0
                } else {
                    ((key ^ ((x / 27 + y / 39) * 71)) % 812 + 1) as f32 * 0.00011
                };
                pixels.cast::<f32>().add(i as usize).write_unaligned(z);
                packed
                    .cast::<u32>()
                    .add(i as usize)
                    .write_unaligned(0x70000000 | (key * 937));
            }
            values.write_bytes(0, CELL_BYTES as usize);
            for i in 0..CELLS as usize * 4 {
                let v = ((i * 971 + scene * 153) % 1031) as f32 * 0.001;
                values
                    .cast::<f32>()
                    .add(i)
                    .write_unaligned(if i % 173 == 0 { v * 100.0 } else { v });
            }
            if scene == 0 {
                values.write_bytes(0, CELLS as usize * 16);
            }
            if scene % 2 == 1 {
                for i in 0..CELLS as usize {
                    values
                        .cast::<[f32; 4]>()
                        .add(i)
                        .write_unaligned([0.3, 0.2, 0.1, 1.0]);
                }
                for i in (2 * CELLS + 1) as usize..CELL_BYTES as usize / 16 {
                    let share = (i % 127) as f32 / 126.0;
                    values
                        .cast::<[f32; 4]>()
                        .add(i)
                        .write_unaligned([share, 0.02, 0.01, 0.05]);
                }
                values
                    .cast::<[f32; 4]>()
                    .add(CELLS as usize)
                    .write_unaligned([1.25, 0.15, 0.04, 1.0]);
            }
            let from = buffer(&image, DXGI_FORMAT_R32_FLOAT);
            let to = texture(&depth);
            let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            if scene != 0 {
                init.list.ResourceBarrier(&[transition(&depth, read, DST)]);
            }
            init.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            init.list.ResourceBarrier(&[transition(&depth, DST, read)]);
        }
        init.note_gpu_work();
        init.close();
        host.execute(&[&init]);
        init.release();
        let [reference, candidate] = passes.each_ref().map(|pass| {
            let list = host.new_list().unwrap();
            let l = &list.list;
            let mut words = [0u32; WORDS];
            words[0] = 6.0f32.to_bits();
            words[2] = 1.0f32.to_bits();
            words[3] = 0.6f32.to_bits();
            words[MOST] = 12.0f32.to_bits();
            words[11] = if scene % 2 == 1 { 1.0f32.to_bits() } else { 0 };
            words[12] = 1;
            words[15] = 0.8f32.to_bits();
            words[16] = 0.9f32.to_bits();
            words[17] = if scene % 2 == 1 { 0.7f32.to_bits() } else { 0 };
            words[LEAST] = 1.0f32.to_bits();
            words[14] = 1.6f32.to_bits();
            words[4..9].copy_from_slice(&[
                0.1f32.to_bits(),
                0.45f32.to_bits(),
                w,
                h,
                0.04f32.to_bits(),
            ]);
            let [gx, gy] = pass.gather_groups;
            // SAFETY: these buffers start in COMMON after each submission.
            // The light texture is restored to DST after each readback.
            unsafe {
                l.CopyTextureRegion(
                    &texture(&light),
                    0,
                    0,
                    0,
                    &buffer(&seed, DXGI_FORMAT_R32_UINT),
                    None,
                );
                l.ResourceBarrier(&[transition(&light, DST, UAV)]);
                l.CopyResource(&pass.cells, &input);
                l.ResourceBarrier(&[transition(&pass.cells, DST, UAV)]);
                l.SetDescriptorHeaps(&[Some(heap.clone())]);
                l.SetComputeRootSignature(&pass.root);
                l.SetComputeRoot32BitConstants(0, WORDS as u32, words.as_ptr().cast(), 0);
                l.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
                let mut uav = heap.GetGPUDescriptorHandleForHeapStart();
                uav.ptr += stride as u64;
                l.SetComputeRootDescriptorTable(2, uav);
                l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
                // The seeded R11G11B10 texture doubles as the radiance input.
                // Keep only reads it, so it remains the reflection input below.
                l.CopyTextureRegion(
                    &texture(&reflection),
                    0,
                    0,
                    0,
                    &reflection_buffer(&seed),
                    None,
                );
                l.ResourceBarrier(&[transition(&reflection, DST, UAV)]);
                uav.ptr += stride as u64;
                l.SetComputeRootDescriptorTable(2, uav);
                l.SetPipelineState(&pass.keep);
                l.Dispatch(8, 9, 1);
                uav_barrier(l);
                uav.ptr -= stride as u64;
                l.SetComputeRootDescriptorTable(2, uav);
                l.SetPipelineState(&pass.mean);
                l.Dispatch(1, 1, 1);
                uav_barrier(l);
                l.SetPipelineState(&pass.place);
                l.Dispatch(8, 9, 1);
                uav_barrier(l);
                l.SetPipelineState(&pass.gather);
                l.Dispatch(gx, gy, 1);
                uav_barrier(l);
                let (raise, [rx, ry]) = pass.raise_for([w, h], 0.0);
                l.SetPipelineState(raise);
                l.Dispatch(w.div_ceil(rx), h.div_ceil(ry), 1);
                let src = D3D12_RESOURCE_STATE_COPY_SOURCE;
                l.ResourceBarrier(&[transition(&light, UAV, src)]);
                l.CopyTextureRegion(
                    &buffer(&back, DXGI_FORMAT_R32_UINT),
                    0,
                    0,
                    0,
                    &texture(&light),
                    None,
                );
                l.ResourceBarrier(&[transition(&light, src, DST)]);

                uav.ptr += stride as u64;
                l.SetComputeRootDescriptorTable(2, uav);
                words[0] = 0.4f32.to_bits();
                words[1] = if scene % 2 == 1 { 0.35f32.to_bits() } else { 0 };
                l.SetComputeRoot32BitConstants(0, WORDS as u32, words.as_ptr().cast(), 0);
                l.SetPipelineState(pass.reflect_for([rw, rh]));
                l.Dispatch(rw.div_ceil(8), rh.div_ceil(8), 1);
                l.ResourceBarrier(&[transition(&reflection, UAV, src)]);
                l.CopyTextureRegion(
                    &reflection_buffer(&reflection_back),
                    0,
                    0,
                    0,
                    &texture(&reflection),
                    None,
                );
                l.ResourceBarrier(&[transition(&reflection, src, DST)]);
                l.ResourceBarrier(&[transition(
                    &pass.points,
                    UAV,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                l.ResourceBarrier(&[transition(
                    &pass.cells,
                    UAV,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                l.CopyBufferRegion(&back, tex_bytes, &pass.points, 0, POINT_BYTES);
                l.CopyBufferRegion(&back, tex_bytes + POINT_BYTES, &pass.cells, 0, CELL_BYTES);
            }
            list.note_gpu_work();
            list.close();
            host.execute(&[&list]);
            list.release();
            // SAFETY: the completed copy filled the entire readback.
            unsafe {
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).unwrap();
                let words =
                    std::slice::from_raw_parts(data.cast::<u32>(), bytes as usize / 4).to_vec();
                back.Unmap(0, Some(&D3D12_RANGE::default()));
                let mut rays = Vec::with_capacity((x * y) as usize);
                reflection_back.Map(0, None, Some(&mut data)).unwrap();
                for row in 0..y {
                    let ptr = data.cast::<u32>().add((row * W) as usize);
                    rays.extend_from_slice(std::slice::from_raw_parts(ptr, x as usize));
                }
                reflection_back.Unmap(0, Some(&D3D12_RANGE::default()));
                (words, rays)
            }
        });
        let ((reference, reflected), (candidate, actual)) = (reference, candidate);
        let mut changed = 0;
        for (i, (&a, &b)) in reflected.iter().zip(&actual).enumerate() {
            assert_eq!(a, b, "reflection {x}x{y} texel {i}");
            let key = i as u32 % x * 3 + i as u32 / x * 17 + scene as u32 * 917;
            changed += usize::from(a != (0x70000000 | (key * 937)));
        }
        assert_eq!(
            changed == 0,
            scene == 4 || scene == 8,
            "sky preservation {scene}"
        );
        for (i, (&a, &b)) in reference.iter().zip(&candidate).enumerate() {
            assert_eq!(a, b, "{w}x{h} word {i}");
        }
        let (output, floats) = reference.split_at((W * H) as usize);
        assert!(output[..w as usize].iter().any(|&v| v >> 27 != 14));
        if w < W || h < H {
            let key = (W - 1) * 3 + (H - 1) * 17 + scene as u32 * 917;
            assert_eq!(output.last(), Some(&(0x70000000 | (key * 937))));
        }
        let (points, history) = floats.split_at(POINT_BYTES as usize / 4);
        assert!(
            history[..CELLS as usize * 4]
                .chunks_exact(4)
                .all(|c| c[3] == 1.0f32.to_bits()
                    && c[..3].iter().all(|&v| f32::from_bits(v).is_finite()))
        );
        assert_eq!(history[CELLS as usize * 4 + 3], 1.0f32.to_bits());
        assert!(points.iter().all(|&x| f32::from_bits(x).is_finite()));
        assert!(points.chunks_exact(4).all(|p| f32::from_bits(p[3]) > 0.0));
    }
}
