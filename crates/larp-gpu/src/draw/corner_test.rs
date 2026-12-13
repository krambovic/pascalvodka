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
    const PASSES: usize = 32;
    const DRAWS: usize = 80;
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
        let (buffer, data) = host.upload_buffer(Pool::Upload, 24).unwrap();
        // SAFETY: two complete dispatch records, filled before submission.
        unsafe {
            data.cast::<[u32; 6]>()
                .write_unaligned([groups, 1, 1, u32::MAX, 1, 1])
        };
        Arc::new(Shadow::pieces(buffer, u64::from(groups) << 16, 24))
    });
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
        for pass in 0..PASSES {
            state.corner_close();
            for i in 0..DRAWS {
                let src = (pass + i) % 4;
                let vertices = (i / 4 + run + pass + 1) as u32;
                let invalid = i == DRAWS - 1;
                let offset = if invalid { 12 } else { 0 };
                let at = state
                    .corner_place(&list, &sources[src], offset, vertices)
                    .unwrap();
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
        if crate::cardzones::times() {
            assert_eq!(
                metrics,
                [
                    PASSES as u64,
                    (PASSES * DRAWS) as u64,
                    (PASSES * 256) as u64,
                    0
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
        assert_eq!(counts.CSInvocations, PASSES as u64 * 256);
        if run >= 4 {
            samples.push((end - start) as f64 * 1e6 / hz as f64);
        }
    }
    list.release();
    if !conversion_samples.is_empty() {
        conversion_samples.sort_by(f64::total_cmp);
        eprintln!(
            "Conversion zones median {:.2} us",
            conversion_samples[conversion_samples.len() / 2]
        );
    }
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "{PASSES} conversions x {DRAWS} draws, GPU median {:.2} us",
        samples[samples.len() / 2]
    );
}
