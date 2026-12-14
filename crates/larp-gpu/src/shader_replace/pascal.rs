//! Offline checks for the Pascal replacement path. No title inputs or assets.
mod amer_wind;
use super::{
    HostShader, HwStage, ROOT_CBV_SPACE, RootType, SAMPLER_SPACE, SLOT_SHIFTS, SLOT_TABLES, StaticSampler, UserData,
};
use crate::host::transition;
use crate::hostmem::Pool;
use larp_shader::emit::{EVERY_ENTRY, SLOT_FAULTS, SLOT_MEMORY};
use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

// Synthetic subset of pipeline::host's compute layout, not a reconstruction
// of the title's root signature. The sampler is unused with history disabled.
pub(super) fn pipeline(
    device: &ID3D12Device,
    hash: &str,
    dwords: u32,
    register: u32,
    dxil: &[u8],
) -> (ID3D12RootSignature, ID3D12PipelineState) {
    let range = D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: u32::from(SLOT_TABLES),
        RegisterSpace: ROOT_CBV_SPACE,
        Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DATA_STATIC_WHILE_SET_AT_EXECUTE,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: super::USER_DATA_SPACE,
                    Num32BitValues: dwords,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_SRV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: u32::from(SLOT_SHIFTS),
                    RegisterSpace: ROOT_CBV_SPACE,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        MaxLOD: f32::MAX,
        ShaderRegister: register,
        RegisterSpace: SAMPLER_SPACE,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED
                    | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED,
            },
        },
    };
    // SAFETY: parameters, sampler and range live through serialization;
    // the blob, root and bytecode live through the respective device calls.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).expect("serialize compute root");
        let blob = blob.unwrap();
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).expect("compute root");
        let pso = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root)),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: dxil.as_ptr().cast(),
                BytecodeLength: dxil.len(),
            },
            ..Default::default()
        };
        let result = device.CreateComputePipelineState::<ID3D12PipelineState>(&pso);
        let root = ManuallyDrop::into_inner(pso.pRootSignature).unwrap();
        (root, result.unwrap_or_else(|e| panic!("compute PSO for {hash}: {e}")))
    }
}

// Exercise the normal apply() path, including the refusal before any mutation.
// Slots 0 and 1 are the descriptor tables at b0 dwords 4 and 5, respectively.
fn selected(hash: &str, dwords: u32, register: u32) -> HostShader {
    assert!(
        larp_shader::emit::sites::missed(),
        "requires a pre-DXR 1.1 host or LARP_RT_MISS=1"
    );
    let miss = super::file(hash, "compute").unwrap().miss.as_ref().unwrap();
    let mut shader = HostShader {
        stage: HwStage::Cs,
        dxil: Vec::new(),
        user_data: (0..dwords)
            .map(|index| match index {
                4 | 5 => UserData {
                    index,
                    slot: (index - 4) as u8,
                    root: RootType::Table,
                    dword: 0,
                },
                _ => UserData {
                    index,
                    slot: 2,
                    root: RootType::Constants,
                    dword: index,
                },
            })
            .collect(),
        samplers: vec![[0; 4]; register as usize + 1],
        static_samplers: vec![StaticSampler::from_words([0; 4]); register as usize + 1],
        root_cbvs: vec![],
        root_srvs: vec![SLOT_TABLES, SLOT_MEMORY],
        root_uavs: vec![SLOT_FAULTS],
        root_indexed_views: vec![],
        half_views: vec![],
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: vec![],
        slot_views: vec![],
    };
    let original = shader.user_data.clone();
    assert!(
        super::apply(hash, "compute", &mut shader).is_none(),
        "{hash}: missing t253"
    );
    assert!(shader.dxil.is_empty());
    assert_eq!(shader.root_srvs, [SLOT_TABLES, SLOT_MEMORY]);
    assert_eq!(shader.root_uavs, [SLOT_FAULTS]);
    assert!(shader.slot_views.is_empty());
    shader.root_srvs.push(SLOT_SHIFTS);
    assert_eq!(super::apply(hash, "compute", &mut shader), Some(miss.path.as_path()));
    assert_eq!(shader.dxil, miss.bytes);
    assert_eq!(shader.user_data, original);
    assert_eq!(shader.user_data_dwords(), dwords);
    assert_eq!(shader.root_srvs, [SLOT_TABLES, SLOT_SHIFTS]);
    assert!(shader.root_uavs.is_empty());
    assert_eq!(shader.slot_views, [(0, EVERY_ENTRY), (1, EVERY_ENTRY)]);
    shader
}

#[test]
#[ignore = "requires LARP_RT_MISS=1 and compiled shader replacements"]
fn miss_replacement_contracts() {
    super::open().unwrap();
    for (hash, dwords, sampler) in super::tests::PASCAL_MISS {
        selected(hash, dwords, sampler);
    }
}

// Dispatch the two non-temporal directional-shadow miss shaders. Their binds
// and 8x4 output routing match. One tile at input x=16, y=0, split into two
// wave32 groups. A 28x14 viewport clips two columns and a row of half-res
// output. Surround the 6x7 expected writes with a nonzero canary.
#[test]
#[ignore = "requires a GTX 1070, Agility SDK and the audited DXC miss binaries"]
fn directional_readback() {
    check_directional(false);
}

// One wave maps two 16x16 input tiles to a 16x8 output. Keep all lanes
// active for the neighbouring-lane reads. Depth 0.5 selects a surface in
// every quad. Move the previous sample outside the viewport: the two miss
// programs write full visibility and one new sample (1 << 8 | 255).
#[test]
#[ignore = "requires a GTX 1070, Agility SDK and the audited DXC miss binaries"]
fn directional_upsample_readback() {
    check_directional(true);
}

fn check_directional(upsample: bool) {
    const W: u32 = 64; // R32_FLOAT row pitch = 256 bytes.
    const H: u32 = 16;
    const SIZE: usize = (W * H) as usize;
    const GUARD: u32 = 0x3f350123;
    const DST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
    const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    const SRC: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
    const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

    let host = crate::host::offline_host().expect("offline D3D12 device");
    assert!(host.pascal_1070());
    super::open().unwrap();
    let device = &host.device;
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
        ..Default::default()
    };
    // SAFETY: the query buffer has exactly the type and size requested.
    unsafe {
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_FORMAT_SUPPORT,
                (&raw mut support).cast(),
                size_of_val(&support) as u32,
            )
            .unwrap();
    }
    assert!(support.Support2.contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_LOAD));
    let upload = |words: &[u32]| {
        let bytes = std::mem::size_of_val(words);
        let (buffer, dst) = host.upload_buffer(Pool::Upload, bytes as u64).unwrap();
        // SAFETY: the upload mapping covers the slice, not yet in GPU use.
        unsafe { std::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), dst, bytes) };
        buffer
    };

    // Heap slot 0: t252 table lists, one heap index per 32 bytes of table.
    // 1: raw zero block (also t253 view shifts); 2: view; 3: light and
    // temporal settings; 4: tile list; 5: depth; 6: half-res shadow output.
    // 7: tile-list base and count; 8: motion vectors for out-of-view history.
    // All entries are plain heap indices, never the high-bit inline-CBV form.
    let mut slots = [1u32; 256];
    const SECOND: usize = 4096;
    for (offset, slot) in [
        (1920, 4),
        (2240, 3),
        (800, 5),
        (960, 5),
        (1664, 5),
        (SECOND + 64, 7),
        (SECOND + 128, 2),
        (SECOND + 320, 6),
        (SECOND + 384, 3),
        (SECOND + 192, 5),
        (SECOND + 224, 5),
        (SECOND + 256, 5),
        (SECOND + 288, 8),
    ] {
        slots[offset / 32] = slot;
    }
    let table = upload(&slots);
    let zero = upload(&[0; 1024]);
    let tile_header = upload(&[0, 2, 0, 0]);
    let mut camera = [0u32; 128];
    camera[2] = 1.0f32.to_bits(); // depth reconstruction numerator
    camera[12] = 1.0f32.to_bits();
    let (w, h) = if upsample { (32.0f32, 16.0f32) } else { (28.0, 14.0) };
    for (field, value) in camera[17..21].iter_mut().zip([w, h, 1.0 / w, 1.0 / h]) {
        *field = value.to_bits();
    }
    let view = upload(&camera);
    let mut params = [0u32; 128];
    params[10] = 1.0f32.to_bits(); // directional light, +Z
    params[13 * 4 + 1] = 1; // invalidate history, no temporal blend
    let light = upload(&params);
    // Bit 2 of the high word requests the far traces. Bit 14 keeps
    // the packed tile index normal when read through RWBuffer<float4>.
    // Non-temporal groups use tile 0; temporal lanes 16..31 use tile 1.
    let tile_seed = upload(&[0x4004_0001, 0, 0, 0, 0x4004_0000, 0, 0, 0]);
    let tile = host.uav_buffer(Pool::Bind, 32).unwrap();
    let mut data = [0u32; SIZE];
    for (i, z) in data.iter_mut().enumerate() {
        let (x, y) = (i % W as usize, i / W as usize);
        // Keep every 2x2 quad uniform, so all four depth choices agree.
        if upsample || (x / 2 + y / 2) % 2 == 0 {
            *z = 0.5f32.to_bits();
        }
    }
    let depth_seed = upload(&data);
    let motion_seed = upload(&[64.0f32.to_bits(); SIZE]);
    let shadow_seed = upload(&[GUARD; SIZE]);
    let back = host.read_back_buffer(Pool::ReadBack, (SIZE * 4) as u64).unwrap();
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: W.into(),
        Height: H,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R32_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let depth = crate::dlssfg::texture(&desc, DST).unwrap();
    let motion = crate::dlssfg::texture(&desc, DST).unwrap();
    let output = crate::dlssfg::texture(
        &D3D12_RESOURCE_DESC {
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..desc
        },
        DST,
    )
    .unwrap();

    // SAFETY: every descriptor is initialized and the views and underlying
    // resources stay live until both synchronous submissions have completed.
    let heap: ID3D12DescriptorHeap = unsafe {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: 9,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .unwrap();
        let stride = device.GetDescriptorHandleIncrementSize(kind) as usize;
        let cpu = |slot: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + slot * stride,
        };
        for (index, buffer) in [(0, &table), (1, &zero), (2, &view), (3, &light), (7, &tile_header)] {
            let raw = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        NumElements: (buffer.GetDesc().Width / 4) as u32,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                        ..Default::default()
                    },
                },
            };
            device.CreateShaderResourceView(buffer, Some(&raw), cpu(index));
        }
        let tile_desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    NumElements: 2,
                    ..Default::default()
                },
            },
        };
        device.CreateUnorderedAccessView(&tile, None::<&ID3D12Resource>, Some(&tile_desc), cpu(4));
        // R32 returns 0,0,1 in yzw, the only material/normal channels used
        // on this path. Depth and these flat inputs can share this SRV.
        device.CreateShaderResourceView(&depth, None, cpu(5));
        device.CreateShaderResourceView(&motion, None, cpu(8));
        device.CreateUnorderedAccessView(&output, None::<&ID3D12Resource>, None, cpu(6));
        heap
    };

    // The copy locations borrow live resources (ManuallyDrop COM fields).
    let tex = |res: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: the location is never used beyond this fixture.
        pResource: unsafe { std::mem::transmute_copy(res) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let buf = |res: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: the location is never used beyond this fixture.
        pResource: unsafe { std::mem::transmute_copy(res) },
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

    let programs = if upsample {
        [
            ("17829ac71aab4e8d", 0xcb14ff01471db20e7fc5fad4e32c4dc5u128),
            ("afeea48bbb9913ad", 0x44020ca639b95c06528d4a1b4be48300u128),
        ]
    } else {
        [
            ("a1b20bc47e3c9597", 0xbc66235e2f400a67420ff1efdcd7418cu128),
            ("e8c962358d862e3f", 0xbb53cfcffb6a205ddf4546d6a3c5c386u128),
        ]
    };
    for (hash, digest) in programs {
        let shader = selected(hash, 16, 1);
        // Bindless accesses are safe only for the two audited command layouts.
        // Re-audit heap indices before updating these validated DXBC hashes.
        assert_eq!(
            shader.dxil[4..20],
            digest.to_be_bytes(),
            "{hash}: unexpected miss binary"
        );
        let (root, pso) = pipeline(device, hash, shader.user_data_dwords(), 1, &shader.dxil);
        let mut words = [0u32; 16];
        words[5] = SECOND as u32;
        let batch = host.new_list().unwrap();
        let list = &batch.list;
        // SAFETY: table entries stay in [1,8], shifted raw accesses have
        // zero bias, tile indices are 0 or 1 and all quads fit the textures.
        // Direct indexing requires installing the heap before the root.
        unsafe {
            list.CopyBufferRegion(&tile, 0, &tile_seed, 0, 32);
            list.CopyTextureRegion(&tex(&motion), 0, 0, 0, &buf(&motion_seed), None);
            list.CopyTextureRegion(&tex(&depth), 0, 0, 0, &buf(&depth_seed), None);
            list.CopyTextureRegion(&tex(&output), 0, 0, 0, &buf(&shadow_seed), None);
            list.ResourceBarrier(&[
                transition(&tile, DST, UAV),
                transition(&depth, DST, READ),
                transition(&motion, DST, READ),
                transition(&output, DST, UAV),
            ]);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.SetComputeRootShaderResourceView(2, zero.GetGPUVirtualAddress());
            list.SetPipelineState(&pso);
            list.Dispatch(if upsample { 1 } else { 2 }, 1, 1);
            list.ResourceBarrier(&[
                transition(&output, UAV, SRC),
                transition(&depth, READ, DST),
                transition(&motion, READ, DST),
                transition(&tile, UAV, D3D12_RESOURCE_STATE_COMMON),
            ]);
            list.CopyTextureRegion(&buf(&back), 0, 0, 0, &tex(&output), None);
            list.ResourceBarrier(&[transition(&output, SRC, DST)]);
        }
        batch.note_gpu_work();
        batch.close();
        host.execute(&[&batch]);
        batch.release();
        // SAFETY: the synchronous submission fully initialized this buffer.
        let result = unsafe {
            device.GetDeviceRemovedReason().expect("dispatch completed on live GPU");
            let mut ptr = std::ptr::null_mut();
            back.Map(0, None, Some(&mut ptr)).unwrap();
            let result = std::slice::from_raw_parts(ptr.cast::<u32>(), SIZE).to_vec();
            back.Unmap(0, Some(&D3D12_RANGE::default()));
            result
        };
        for (i, &got) in result.iter().enumerate() {
            let (x, y) = (i as u32 % W, i as u32 / W);
            let expected = if upsample {
                if x < 16 && y < 8 { 0x1ff } else { GUARD }
            } else if !(8..14).contains(&x) || y >= 7 {
                GUARD
            } else if (x + y) % 2 == 0 {
                255 // fully lit miss, no contact hit or history bits
            } else {
                0 // sky
            };
            assert_eq!(got, expected, "{hash}: shadow ({x},{y})");
        }
        if upsample {
            eprintln!("{hash}: 128 lit misses with one sample, 896 untouched guards");
        } else {
            eprintln!("{hash}: 21 lit misses, 21 sky pixels, 982 untouched guards");
        }
    }
}
