//! Synthetic producer/consumer check for the barrier between mesh conversion
//! and ExecuteIndirect. Run alone so the recent-source cache stays predictable.

use super::{State, corner_signature};
use crate::host::{compile, host, root_signature_from_params};
use crate::hostmem::Pool;
use crate::shadow::Shadow;
use std::sync::Arc;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_POINTLIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::s;

#[test]
#[ignore = "requires D3D12 pipeline statistics and timestamps, run in isolation"]
fn corner_indirect_consumes_four_sources() {
    if std::env::var("LARP_TEST_MESH_SWEEP").as_deref() == Ok("1") {
        // Vary only the number of distinct input offsets, not the work drawn.
        for records in [1, 16, 20, 64] {
            run_corner_batches(Some(records), None);
        }
    } else {
        run_corner_batches(None, None);
    }
}

#[test]
#[ignore = "requires isolated D3D12 indirect draws and pipeline statistics"]
fn compact_corner_runs_preserve_vertex_counts() {
    for compact in [false, true, true, false] {
        eprintln!("contiguous records, compact = {compact}");
        run_corner_batches(None, Some(compact));
    }
}

#[test]
#[ignore = "requires isolated D3D12 shadow registrations"]
fn compact_corner_requires_one_scalar_source_across_nested_buffers() {
    use crate::shadow;

    struct Registration(usize, u64);
    impl Registration {
        fn new(resource: usize, address: u64, bytes: u64) -> Self {
            shadow::register(resource, address, bytes);
            Self(resource, address)
        }
    }
    impl Drop for Registration {
        fn drop(&mut self) {
            shadow::unregister(self.0, self.1);
        }
    }

    host().unwrap();
    let data = Box::new([0u32; 3 * 64]);
    let base = data.as_ptr() as u64;
    let _outer = Registration::new(1, base, 64 * 12);
    let mut memo = super::Memo::default();
    let outer = memo.mesh_run_source(base, 64).unwrap();
    assert!(Arc::ptr_eq(&memo.mesh_run_source(base + 12, 8).unwrap(), &outer));
    assert!(memo.mesh_run_source(base + 1, 8).is_none());
    assert!(memo.mesh_run_source(base + 12, 64).is_none());

    // Warm the memo before each registration. The whole span still fits
    // the outer copy, but the first, interior or last scalar read differs.
    for (record, length) in [(0, 1), (4, 2), (7, 1)] {
        let at = base + record * 12;
        {
            let _inner = Registration::new(2, at, length * 12);
            assert!(Arc::ptr_eq(&shadow::find(base, 8 * 12).unwrap(), &outer));
            assert!(!Arc::ptr_eq(&shadow::find(at, 12).unwrap(), &outer));
            assert!(memo.mesh_run_source(base, 8).is_none());
        }
        assert!(Arc::ptr_eq(&memo.mesh_run_source(base, 8).unwrap(), &outer));
    }
}

fn input(src: usize, i: usize) -> [u32; 3] {
    let x = i as u32 + 1;
    match (src, i % 7) {
        (3, _) | (1, 0) => [0, 1, 1],
        (1, 1) => [u32::MAX, 1, 1],
        (1, 2) => [x, 0, 1],
        (1, 3) => [x, 1, 0],
        _ => [x, 1, 1],
    }
}

fn run_corner_batches(valid_per_source: Option<usize>, contiguous: Option<bool>) {
    const PASSES: usize = 32;
    // Each pass ends with a distinct invalid record. At capacity it
    // replaces the last valid job instead of opening another batch.
    let (draws, jobs) = match valid_per_source {
        Some(n) => (256, (4 * n + 1).min(256)),
        None => (80, 80),
    };
    let compact = contiguous == Some(true);
    let records = if contiguous.is_some() { 64 } else { valid_per_source.unwrap_or(1) };
    type Stats = D3D12_QUERY_DATA_PIPELINE_STATISTICS;
    let host = host().unwrap();
    let device = &host.device;
    let hz = host.graphics_timestamp_frequency().unwrap();
    let root = root_signature_from_params(device, &[]).unwrap();
    let vs = compile(
        "float4 main(uint v:SV_VertexID):SV_Position { return float4(2+v,0,0,1); }",
        s!("main"),
        s!("vs_5_1"),
    )
    .unwrap();
    // SAFETY: the empty root signature and vertex bytecode live through PSO creation.
    let pso: ID3D12PipelineState = unsafe {
        device
            .CreateGraphicsPipelineState(&D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: vs.as_ptr().cast(),
                    BytecodeLength: vs.len(),
                },
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            })
            .unwrap()
    };
    let heap = |kind, count| {
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: kind,
            Count: count,
            NodeMask: 0,
        };
        let mut result: Option<ID3D12QueryHeap> = None;
        // SAFETY: the descriptor and output live through the call.
        unsafe { device.CreateQueryHeap(&desc, &mut result) }.unwrap();
        result.unwrap()
    };
    let stats = heap(D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS, 1);
    let times = heap(D3D12_QUERY_HEAP_TYPE_TIMESTAMP, 2);
    let back = host
        .read_back_buffer(Pool::ReadBack, 16 + size_of::<Stats>() as u64)
        .unwrap();
    let sources = [1u32, 2, 3, 4].map(|groups| {
        let bytes = (records + 1) as u64 * 12;
        let (buffer, data) = host.upload_buffer(Pool::Upload, bytes).unwrap();
        for i in 0..=records {
            let x = if i == records { u32::MAX } else { groups };
            // SAFETY: records + 1 complete dispatch records, filled before submission.
            let xyz = if contiguous.is_some() { input(groups as usize - 1, i) } else { [x, 1, 1] };
            unsafe { data.cast::<[u32; 3]>().add(i).write_unaligned(xyz) };
        }
        Arc::new(Shadow::pieces(buffer, u64::from(groups) << 16, bytes))
    });
    const BLOCK: usize = 1040;
    let check = host.read_back_buffer(Pool::ReadBack, (BLOCK * PASSES) as u64).unwrap();
    let sig = corner_signature().unwrap();
    let list = host.new_list().unwrap();
    let l = &list.list;
    let mut state = Box::<State>::default();
    // Prime the three previous sources before the first measured pass.
    for source in &sources[1..] {
        state.corner_close();
        state.corner_place(&list, source, 0, 1).unwrap();
    }
    state.corner_close();
    crate::meshemu::take_batches();
    let mut samples = Vec::new();
    let mut conversion_samples = Vec::new();
    for run in 0..15 {
        if run != 0 {
            list.reset();
        }
        // SAFETY: open direct list, matching heap types and live objects.
        unsafe {
            l.SetGraphicsRootSignature(&root);
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_POINTLIST);
            l.BeginQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0);
            l.EndQuery(&times, D3D12_QUERY_TYPE_TIMESTAMP, 0);
        }
        let mut expected = 0u64;
        let mut verify = Vec::new();
        for pass in 0..PASSES {
            state.corner_close();
            if contiguous.is_some() {
                let src = pass % 4;
                let n = [8, 15, 31, 32, 33, 47, 63, 64][pass / 4];
                let vertices = (pass + run + 1) as u32;
                let source = &sources[src];
                let mut live = Vec::new();
                for i in 0..n {
                    let [x, y, z] = input(src, i);
                    if (1..=65535).contains(&x) && y != 0 && z != 0 {
                        live.push([vertices, x, 0, 0]);
                        expected += u64::from(vertices) * u64::from(x);
                    }
                }
                if compact {
                    let addr = source.gpu(source.span().0);
                    let batch = crate::meshemu::compact_run(&list, addr, vertices, n).unwrap();
                    crate::cardzones::own(&list, "synthetic point draws");
                    // SAFETY: all buffers stay alive through synchronous execution.
                    unsafe {
                        l.SetPipelineState(&pso);
                        l.ExecuteIndirect(sig, n as u32, &batch.buffer, batch.base, Some(&batch.buffer), batch.count_at);
                        if run == 0 {
                            l.CopyBufferRegion(&check, (pass * BLOCK) as u64, &batch.buffer, batch.base, (16 * n + 4) as u64);
                        }
                    }
                    verify.push((n, live));
                } else {
                    for i in 0..n {
                        let at = state.corner_place(&list, source, i as u64 * 12, vertices).unwrap();
                        let batch = state.corner.as_ref().unwrap();
                        // SAFETY: one live record per call, same source as above.
                        unsafe {
                            if i == 0 {
                                crate::cardzones::own(&list, "synthetic point draws");
                                l.SetPipelineState(&pso);
                            }
                            l.ExecuteIndirect(sig, 1, &batch.scratch, at, None, 0);
                        }
                    }
                }
                continue;
            }
            let mut first = None;
            for i in 0..draws {
                let src = (pass + i) % 4;
                let variation = if valid_per_source.is_some() { 0 } else { i / 4 };
                let vertices = (variation + run + pass + 1) as u32;
                let invalid = i == draws - 1;
                let record = if invalid { records } else { (i / 4) % records };
                let offset = record as u64 * 12;
                let at = state
                    .corner_place(&list, &sources[src], offset, vertices)
                    .unwrap();
                let slot = if invalid { jobs - 1 } else { i % (jobs - 1) };
                assert_eq!(at, *first.get_or_insert(at) + slot as u64 * 16);
                let batch = state.corner.as_ref().unwrap();
                if !invalid {
                    expected += u64::from(vertices) * (src as u64 + 1);
                }
                // SAFETY: each pass initially sets a compute PSO. Restore the
                // graphics PSO before fetching each live 16-byte draw record.
                if i == 0 {
                    crate::cardzones::own(&list, "synthetic point draws");
                }
                unsafe {
                    if i == 0 {
                        l.SetPipelineState(&pso);
                    }
                    l.ExecuteIndirect(sig, 1, &batch.scratch, at, None, 0);
                }
            }
        }
        state.corner_close();
        let metrics = crate::meshemu::take_batches();
        if contiguous.is_some() {
            if compact { assert_eq!(metrics, [0; 4]); }
        } else if crate::cardzones::times() {
            assert_eq!(
                metrics,
                [
                    PASSES as u64,
                    (PASSES * jobs) as u64,
                    (PASSES * 256) as u64,
                    if jobs == 256 { PASSES as u64 } else { 0 }
                ]
            );
        } else {
            assert_eq!(metrics, [0; 4]);
        }
        // SAFETY: both timestamp slots and the statistics query are complete
        // before resolution. Their destination ranges do not overlap.
        unsafe {
            l.EndQuery(&times, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            l.EndQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0);
            l.ResolveQueryData(&times, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            l.ResolveQueryData(
                &stats,
                D3D12_QUERY_TYPE_PIPELINE_STATISTICS,
                0,
                1,
                &back,
                16,
            );
        }
        list.note_gpu_work();
        list.close();
        host.execute(&[&list]);
        if crate::cardzones::times() {
            let (zones, ticks) = list.zones.conversion_sample();
            // The first recording includes the three consecutive priming
            // passes in the first conversion zone.
            assert_eq!(zones, PASSES);
            assert!(ticks > 0);
            if run >= 4 {
                conversion_samples.push(ticks as f64 * 1e6 / hz as f64);
            }
        }
        // SAFETY: execute waits for completion. Read owned copies before unmapping.
        let ([start, end], counts) = unsafe {
            let mut mapped = std::ptr::null_mut();
            back.Map(0, None, Some(&mut mapped)).unwrap();
            let ticks = mapped.cast::<[u64; 2]>().read_unaligned();
            let counts = mapped.byte_add(16).cast::<Stats>().read_unaligned();
            back.Unmap(0, Some(&D3D12_RANGE::default()));
            (ticks, counts)
        };
        assert_eq!(counts.IAVertices, expected, "recording {run}");
        assert_eq!(counts.CSInvocations, PASSES as u64 * if compact { 64 } else { 256 });
        if run == 0 && compact {
            // SAFETY: each copy occupies at most one block. Compare only the
            // live prefix and count after completion, ignoring unused records.
            unsafe {
                let mut data = std::ptr::null_mut();
                check.Map(0, None, Some(&mut data)).unwrap();
                for (pass, (n, live)) in verify.iter().enumerate() {
                    let at = data.byte_add(pass * BLOCK);
                    assert_eq!(at.byte_add(n * 16).cast::<u32>().read_unaligned(), live.len() as u32);
                    for (i, record) in live.iter().enumerate() {
                        assert_eq!(at.cast::<[u32; 4]>().add(i).read_unaligned(), *record);
                    }
                }
                check.Unmap(0, Some(&D3D12_RANGE::default()));
            }
        }
        if run >= 4 {
            samples.push((end - start) as f64 * 1e6 / hz as f64);
        }
    }
    list.release();
    if !conversion_samples.is_empty() {
        conversion_samples.sort_by(f64::total_cmp);
        eprintln!(
            "Conversion zones median {:.2} us ({jobs} unique jobs per batch)",
            conversion_samples[conversion_samples.len() / 2]
        );
    }
    samples.sort_by(f64::total_cmp);
    if contiguous.is_some() {
        eprintln!("{PASSES} conversions, 1172 records, median {:.2} us", samples[samples.len() / 2]);
        return;
    }
    eprintln!(
        "{PASSES} conversions x {draws} draws, GPU median {:.2} us ({jobs} unique jobs per batch)",
        samples[samples.len() / 2]
    );
}

/// Run only in the fresh directory prepared by scripts/tests/test-mesh-proxy.ps1.
/// Use a raw device: no application driver profile, presentation stack or title.
#[test]
#[ignore = "requires the isolated, hash-checked MeshEmu fixture and a GTX 1070"]
fn mesh_proxy_counted_draw_preserves_counts() {
    use std::os::windows::ffi::OsStrExt;
    use std::time::{Duration, Instant};
    use windows::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_12_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIFactory4};
    use windows::core::Interface;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleHandleExW, GetModuleHandleW,
    };

    let exe = std::env::current_exe().unwrap();
    let ms = std::fs::read(exe.with_file_name("synthetic.ms.dxil")).expect("use test-mesh-proxy.ps1");
    assert!(crate::meshemu::patch(), "MeshEmu not loaded beside the test executable");
    // SAFETY: query DXGI adapters and create a device only on the target hardware.
    let device: ID3D12Device = unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter = (0..)
            .map_while(|i| factory.EnumAdapters1(i).ok())
            .find(|a| a.GetDesc1().is_ok_and(|d| (d.VendorId, d.DeviceId) == (0x10de, 0x1b81)))
            .expect("requires 10de:1b81");
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        device.unwrap()
    };
    let root = root_signature_from_params(
        &device,
        &[
            crate::host::root_param_constants(0, 1),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
        ],
    ).unwrap();
    #[repr(C, align(8))]
    struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);
    #[repr(C)]
    struct MeshStream {
        root: Sub<*mut std::ffi::c_void>,
        ms: Sub<D3D12_SHADER_BYTECODE>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D3D12_DEPTH_STENCIL_DESC>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
    }
    let mut stream = MeshStream {
        root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
        ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, D3D12_SHADER_BYTECODE {
            pShaderBytecode: ms.as_ptr().cast(),
            BytecodeLength: ms.len(),
        }),
        raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        }),
        depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, D3D12_DEPTH_STENCIL_DESC::default()),
        topology: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE),
    };
    let device2 = device.cast::<ID3D12Device2>().unwrap();
    // SAFETY: all stream subobjects, MS bytes and root remain live.
    let pso: ID3D12PipelineState = unsafe {
        device2.CreatePipelineState(&D3D12_PIPELINE_STATE_STREAM_DESC {
            SizeInBytes: size_of::<MeshStream>(),
            pPipelineStateSubobjectStream: std::ptr::from_mut(&mut stream).cast(),
        }).expect("proxy rejected the synthetic mesh PSO")
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let vertices = loop {
        let n = crate::meshemu::corner(&pso);
        if n != 0 { break n; }
        assert!(Instant::now() < deadline, "no MeshEmu corner conversion within 20 s");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(vertices <= 3 * 256 && vertices.is_multiple_of(3));
    eprintln!("10de:1b81 MeshEmu corner conversion: {vertices} vertices per group");

    let buffer = |kind, state, size| {
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: a fully described committed CPU-visible buffer.
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..crate::poolheap::buffer_desc(size) },
                state, None, &mut resource,
            ).unwrap();
        }
        resource.unwrap()
    };
    // Offset zero and every tail record are live, not zero padding. Ignoring
    // either offset, dropping the count buffer or drawing all eight will fail.
    let mut records = [[0u32; 4]; 12];
    records[0] = [vertices, 11, 0, 0];
    for (i, record) in records.iter_mut().enumerate().take(9).skip(1) {
        *record = [vertices, i as u32, 0, 0];
    }
    records[9][0] = 3;
    records[10][0] = 0;
    records[11][0] = 8;
    type Stats = D3D12_QUERY_DATA_PIPELINE_STATISTICS;
    let args = buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, size_of_val(&records) as u64);
    let back = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, size_of::<[Stats; 4]>() as u64);
    let dll: Vec<u16> = exe.with_file_name("d3d12.dll").as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: one private queue and list; all objects stay live until the
    // bounded fence wait. Every possible argument, count and query fits.
    unsafe {
        let mut data = std::ptr::null_mut();
        args.Map(0, Some(&D3D12_RANGE::default()), Some(&mut data)).unwrap();
        data.cast::<[[u32; 4]; 12]>().write_unaligned(records);
        args.Unmap(0, None);
        let mut sig: Option<ID3D12CommandSignature> = None;
        let argument = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE_DRAW, ..Default::default() };
        device.CreateCommandSignature(&D3D12_COMMAND_SIGNATURE_DESC {
            ByteStride: crate::meshemu::SLOT, NumArgumentDescs: 1, pArgumentDescs: &argument, NodeMask: 0,
        }, None::<&ID3D12RootSignature>, &mut sig).unwrap();
        let sig = sig.unwrap();
        let mut stats: Option<ID3D12QueryHeap> = None;
        device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC {
            Type: D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS, Count: 4, NodeMask: 0,
        }, &mut stats).unwrap();
        let stats = stats.unwrap();
        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()).unwrap();
        let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList = device.CreateCommandList(
            0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None::<&ID3D12PipelineState>,
        ).unwrap();
        // Merely loading the proxy does not prove that this list is hooked.
        let hook = list.vtable().ExecuteIndirect as *const ();
        let mut owner = std::ptr::null_mut();
        assert_ne!(GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (list.vtable().ExecuteIndirect as *const ()).cast(), &mut owner,
        ), 0);
        assert_eq!(owner, GetModuleHandleW(dll.as_ptr()), "ExecuteIndirect is not handled by the staged proxy");
        list.SetGraphicsRootSignature(&root);
        list.SetGraphicsRoot32BitConstant(0, 1, 0);
        // GENERIC_READ also covers the VS reading the initialized prefix
        // word. The actual indirect argument records start at byte 16.
        list.SetGraphicsRootShaderResourceView(1, args.GetGPUVirtualAddress());
        list.SetPipelineState(&pso);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        for i in 0..4 {
            list.BeginQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, i);
            if i == 0 {
                for j in 1..=3 {
                    list.ExecuteIndirect(&sig, 1, &args, j * 16, None, 0);
                }
            } else {
                list.ExecuteIndirect(&sig, 8, &args, 16, Some(&args), (8 + u64::from(i)) * 16);
            }
            list.EndQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, i);
        }
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let finish_four = |value: u64| {
            list.ResolveQueryData(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0, 4, &back, 0);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            queue.Signal(&fence, value).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            while fence.GetCompletedValue() < value {
                assert!(Instant::now() < deadline, "proxy queue did not complete");
                std::thread::sleep(Duration::from_millis(1));
            }
            device.GetDeviceRemovedReason().unwrap();
            let mut mapped = std::ptr::null_mut();
            back.Map(0, None, Some(&mut mapped)).unwrap();
            let read = mapped.cast::<[Stats; 4]>().read_unaligned();
            back.Unmap(0, Some(&D3D12_RANGE::default()));
            read.map(|stat| stat.IAVertices)
        };
        let actual = finish_four(1);
        let expected = [6u64, 6, 0, 36].map(|groups| groups * u64::from(vertices));
        eprintln!("MeshEmu hooked DRAW scalar/partial/empty/full: {actual:?}");
        assert_eq!(actual, expected);

        // Model the tail of pass 25 after its 384-word stream handoff:
        // records 34..63 land at slots 761..790 for unique SOURCE jobs.
        // Both sides of the table boundary are live, with holes inside
        // each span. This checks only consumption of the converted records.
        const CUT: usize = 3 * 256;
        const FIRST: usize = CUT - 7;
        const END: usize = CUT + 22;
        let mut slots = [[0u32; 4]; END + 1];
        slots[0] = [vertices, 11, 0, 0]; // live prefix for the raw VS input
        slots[FIRST - 1] = [vertices, 34, 0, 0];
        slots[END] = [vertices, 67, 0, 0];
        for (i, slot) in slots[FIRST..END].iter_mut().enumerate() {
            let [x, y, z] = input(1, 34 + i);
            if (1..=65535).contains(&x) && y != 0 && z != 0 {
                *slot = [vertices, x, 0, 0];
            }
        }
        let bytes = size_of_val(&slots);
        let stride = u64::from(crate::meshemu::SLOT);
        assert_eq!(stride, 16);
        let fixed = buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ, bytes as u64);
        // SAFETY: all slots including the live guard records fit; the
        // previous submission completed before reusing its list and queries.
        let mut dst = std::ptr::null_mut();
        fixed.Map(0, Some(&D3D12_RANGE::default()), Some(&mut dst)).unwrap();
        std::ptr::copy_nonoverlapping(slots.as_ptr().cast::<u8>(), dst.cast::<u8>(), bytes);
        fixed.Unmap(0, None);
        list.Reset(&alloc, None).unwrap();
        assert_eq!(list.vtable().ExecuteIndirect as *const (), hook);
        list.SetGraphicsRootSignature(&root);
        list.SetGraphicsRoot32BitConstant(0, 1, 0);
        list.SetGraphicsRootShaderResourceView(1, fixed.GetGPUVirtualAddress());
        list.SetPipelineState(&pso);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        for i in 0..4 {
            let (start, n) = if i % 2 == 0 { (FIRST, 7u32) } else { (CUT, 22) };
            let at = start as u64 * stride;
            list.BeginQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, i);
            if i < 2 {
                for j in 0..n {
                    list.ExecuteIndirect(&sig, 1, &fixed, at + u64::from(j) * stride, None, 0);
                }
            } else {
                list.ExecuteIndirect(&sig, n, &fixed, at, None, 0);
            }
            list.EndQuery(&stats, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, i);
        }
        let actual = finish_four(2);
        let expected = [116u64, 537, 116, 537].map(|groups| groups * u64::from(vertices));
        assert_eq!(actual, expected);
        println!("MeshEmu hooked DRAW 7+22 scalar/fixed: {actual:?}");
    }
}
