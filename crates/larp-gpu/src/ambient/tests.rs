use super::*;
use crate::host::transition;
use crate::hostmem::Pool;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_FLOAT, DXGI_SAMPLE_DESC};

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
fn both_ambient_mean_variants_compile() {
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
    assert_eq!(passes[0].gather_groups, [20, 12]);
    assert!(!passes[0].staged_mean && passes[1].staged_mean);
    assert_eq!(
        passes[1].gather_groups,
        [5, 15],
        "unexpected shader fallback"
    );
    let depth = crate::dlssfg::texture(
        &D3D12_RESOURCE_DESC {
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
        },
        DST,
    )
    .unwrap();
    // SAFETY: one live, shader-visible descriptor points at the depth texture.
    let heap: ID3D12DescriptorHeap = unsafe {
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .unwrap();
        device.CreateShaderResourceView(&depth, None, heap.GetCPUDescriptorHandleForHeapStart());
        heap
    };
    let (image, pixels) = host
        .upload_buffer(Pool::Upload, u64::from(W * H * 4))
        .unwrap();
    let (input, values) = host.upload_buffer(Pool::Upload, CELL_BYTES).unwrap();
    // Include the temporal RGB mean and its valid bit after the point data.
    let bytes = POINT_BYTES + 16;
    let back = host.read_back_buffer(Pool::ReadBack, bytes).unwrap();
    for (scene, [w, h]) in [
        [960, 544],
        [1112, 624],
        [1280, 720],
        [1111, 621],
        [736, 416],
        [848, 480],
    ]
    .into_iter()
    .enumerate()
    {
        let init = host.new_list().unwrap();
        // SAFETY: the two uploads are fully mapped and any previous run has
        // completed. Row pitch is 5120 bytes. Alternate fresh and warm history.
        unsafe {
            for i in 0..W * H {
                let (x, y) = (i % W, i / W);
                let key = x * 3 + y * 17 + scene as u32 * 917;
                let z = if scene == 4 || key % 19 == 0 {
                    0.0
                } else {
                    ((key ^ ((x / 27 + y / 39) * 71)) % 812 + 1) as f32 * 0.00011
                };
                pixels.cast::<f32>().add(i as usize).write_unaligned(z);
            }
            values.write_bytes(0, CELL_BYTES as usize);
            for i in 0..CELLS as usize * 4 {
                let v = ((i * 971 + scene * 153) % 1031) as f32 * 0.001;
                values
                    .cast::<f32>()
                    .add(i)
                    .write_unaligned(if i % 173 == 0 { v * 100.0 } else { v });
            }
            if scene % 2 == 1 {
                values
                    .cast::<[f32; 4]>()
                    .add(CELLS as usize)
                    .write_unaligned([1.25, 0.15, 0.04, 1.0]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&image),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R32_FLOAT,
                            Width: W,
                            Height: H,
                            Depth: 1,
                            RowPitch: W * 4,
                        },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&depth),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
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
            words[4..9].copy_from_slice(&[
                0.1f32.to_bits(),
                0.45f32.to_bits(),
                w,
                h,
                0.04f32.to_bits(),
            ]);
            let [gx, gy] = pass.gather_groups;
            // SAFETY: these buffers start in COMMON after each submission.
            // Only depth, cells and points are accessed by these shaders.
            unsafe {
                l.CopyResource(&pass.cells, &input);
                l.ResourceBarrier(&[transition(&pass.cells, DST, UAV)]);
                l.SetDescriptorHeaps(&[Some(heap.clone())]);
                l.SetComputeRootSignature(&pass.root);
                l.SetComputeRoot32BitConstants(0, WORDS as u32, words.as_ptr().cast(), 0);
                l.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
                l.SetComputeRootUnorderedAccessView(3, pass.cells.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(4, pass.points.GetGPUVirtualAddress());
                l.SetPipelineState(&pass.mean);
                l.Dispatch(1, 1, 1);
                uav_barrier(l);
                l.SetPipelineState(&pass.place);
                l.Dispatch(8, 9, 1);
                uav_barrier(l);
                l.SetPipelineState(&pass.gather);
                l.Dispatch(gx, gy, 1);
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
                l.CopyBufferRegion(&back, 0, &pass.points, 0, POINT_BYTES);
                l.CopyBufferRegion(&back, POINT_BYTES, &pass.cells, CELLS * 16, 16);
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
                words
            }
        });
        for (i, (&a, &b)) in reference.iter().zip(&candidate).enumerate() {
            assert!(f32::from_bits(a).is_finite());
            assert_eq!(a, b, "{w}x{h} word {i}");
        }
        assert_eq!(reference.last(), Some(&1.0f32.to_bits()));
        assert!(
            reference
                .chunks_exact(4)
                .all(|p| f32::from_bits(p[3]) > 0.0)
        );
    }
}
