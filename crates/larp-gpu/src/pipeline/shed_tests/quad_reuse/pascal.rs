//! Test the actual selected VS/PS bytes on D3D12, not an in-title draw or
//! the driver's decision to retry a real replacement. No command submission.
use super::{
    Arc, DXIL_FIXTURES, Shader, host, host_shader, position_after_texcoord, position_output,
    position_register, quad_mask_stage, rebalance, shader, translated,
};
use crate::host::{offline_host, root_param_constants, root_signature_from_params};
use larp_shader::{FourCC, HwStage};
use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D32_FLOAT, DXGI_SAMPLE_DESC};

#[test]
#[ignore = "requires an isolated GTX 1070 and D3D12 Agility SDK"]
fn quad_fallback_links_generated_depth_only_psos_on_pascal() {
    let _fixture = DXIL_FIXTURES.lock().unwrap_or_else(|e| e.into_inner());
    let gpu = offline_host().expect("offline D3D12 device");
    assert_eq!(gpu.adapter_ids(), Some((0x10de, 0x1b81)));

    // stub_vs reads a pixel input signature and emits a complete hashed
    // DXIL container. The signature-only test bytes never go to the driver.
    let vertex = |mut layout: Vec<u8>, replaced: bool| {
        assert_eq!(&layout[36..40], b"OSG1");
        layout[36..40].copy_from_slice(b"ISG1");
        let vs = larp_shader::emit::host::stub_vs(&host_shader(layout)).unwrap();
        assert_eq!(vs.stage, HwStage::Vs);
        assert!(larp_shader::Container::parse(&vs.dxil).unwrap().part(FourCC::DXIL).is_some());
        let mut t = translated(vs.dxil, replaced);
        t.host.stage = HwStage::Vs;
        t
    };
    let first = Arc::new(shader("vertex", b"fixture", Some(vertex(position_output(), true)), None));
    assert!(first.unreplaced.set(Some(vertex(position_after_texcoord(), false))).is_ok());
    let pair = |fallback: bool, register: u32| {
        let (pixel, source) = quad_mask_stage(&first, fallback, Shader::dxil_bytes).unwrap();
        assert_eq!(pixel.translated().unwrap().host.user_data_dwords(), 4);
        let stages = [
            (&first, D3D12_SHADER_VISIBILITY_VERTEX, false),
            (&pixel, D3D12_SHADER_VISIBILITY_PIXEL, false),
        ];
        let mut bytes = host::stage_dxils(&stages, fallback, Some(source), Shader::dxil_bytes);
        let vs = bytes[0].take().unwrap();
        let ps = bytes[1].take().unwrap();
        assert_eq!(position_register(&vs, FourCC::OSG1), register);
        assert_eq!(position_register(&ps, FourCC::ISG1), register);
        (vs, ps)
    };
    let normal = pair(false, 0);
    let retry = pair(true, 1);
    rebalance(first.translated().unwrap());
    rebalance(first.unreplaced_translated().unwrap());

    // One 16-byte quad-mask cbuffer, b0 space0. A DSV makes PS discard
    // observable even though neither synthetic pixel shader writes color.
    assert_eq!(larp_shader::emit::USER_DATA_SPACE, 0);
    let mut constants = root_param_constants(0, 4);
    constants.ShaderVisibility = D3D12_SHADER_VISIBILITY_PIXEL;
    let root = root_signature_from_params(&gpu.device, &[constants]).unwrap();
    let code = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
    let link = |vs: &[u8], ps: &[u8]| {
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root.clone())),
            VS: code(vs),
            PS: code(ps),
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            DSVFormat: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        // SAFETY: the two generated containers and root outlive this call.
        let result = unsafe { gpu.device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&desc) };
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        result
    };
    let _normal = link(&normal.0, &normal.1).expect("replacement r0/r0");
    let _retry = link(&retry.0, &retry.1).expect("unreplaced retry r1/r1");
    // Some runtimes can accept a mismatched system-value register. If
    // accepted, the matched PSOs still passed but no refusal was reproduced.
    let control = match link(&retry.0, &normal.1) {
        Ok(_) => "accepted (no refusal reproduced)",
        Err(e) if e.code() == windows::Win32::Foundation::E_INVALIDARG => "rejected (E_INVALIDARG)",
        Err(e) => panic!("unexpected failure on the mixed-signature control: {e}"),
    };
    // SAFETY: the device remains alive; no work has been submitted.
    unsafe { gpu.device.GetDeviceRemovedReason() }.expect("live GTX 1070");
    eprintln!("10de:1b81 depth PSOs: r0/r0 and r1/r1 accepted; historical r1/r0 {control}");
}
