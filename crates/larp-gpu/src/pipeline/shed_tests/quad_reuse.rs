//! CPU checks use synthetic output signatures. The separate ignored Pascal
//! test turns those layouts into executable shaders. Neither uses title data.
use super::*;
use std::cell::Cell;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_SHADER_VISIBILITY_MESH, D3D12_SHADER_VISIBILITY_PIXEL, D3D12_SHADER_VISIBILITY_VERTEX,
};

#[cfg(windows)]
mod pascal;

fn position_output() -> Vec<u8> {
    let mut bytes = b"DXBC".to_vec();
    bytes.extend([0; 16]); // unused digest
    for word in [1u32, 96, 1, 36] { // version, total bytes, part count and offset
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"OSG1");
    // Part length; one 32-byte row at offset 8, name at 40, float4 position at row 0.
    for word in [52u32, 1, 8, 0, 40, 0, 1, 3, 0, 15, 0] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"SV_Position\0");
    assert_eq!(bytes.len(), 96);
    bytes
}

// Unlike the replacement (r0), the translated first stage writes an
// interpolant in r0 and SV_Position in r1. This is signature data only,
// not a device-ready vertex/mesh shader or a claim about a title shader.
fn position_after_texcoord() -> Vec<u8> {
    let mut bytes = b"DXBC".to_vec();
    bytes.extend([0; 16]);
    for word in [1u32, 140, 1, 36] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"OSG1");
    for word in [
        96u32, 2, 8, // part size, count, table offset
        0, 72, 0, 0, 3, 0, 15, 0, // TEXCOORD0, r0
        0, 84, 0, 1, 3, 1, 15, 0, // SV_Position, r1
    ] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(b"TEXCOORD\0\0\0\0SV_Position\0");
    assert_eq!(bytes.len(), 140);
    bytes
}

fn position_register(dxil: &[u8], part: larp_shader::FourCC) -> u32 {
    let container = larp_shader::Container::parse(dxil).unwrap();
    let bytes = container.part(part).unwrap().data;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let base = word(4) as usize;
    let row = (0..word(0) as usize)
        .map(|n| base + 32 * n)
        .find(|&at| word(at + 12) == 1)
        .expect("SV_Position");
    word(row + 20)
}

#[test]
fn quad_fallback_must_generate_the_pixel_input_from_the_retried_stage() {
    use larp_shader::FourCC;
    let _fixture = DXIL_FIXTURES.lock().unwrap_or_else(|e| e.into_inner());
    for (stage, kind, visibility) in [
        ("vertex", larp_shader::HwStage::Vs, D3D12_SHADER_VISIBILITY_VERTEX),
        ("mesh", larp_shader::HwStage::Ms, D3D12_SHADER_VISIBILITY_MESH),
    ] {
        let mut replacement = translated(position_output(), true);
        replacement.host.stage = kind;
        let mut original = translated(position_after_texcoord(), false);
        original.host.stage = kind;
        let first = Arc::new(shader(stage, b"source", Some(replacement), None));
        assert!(first.unreplaced.set(Some(original)).is_ok());
        let probe = |_: &[u8], _: bool| Some(Arc::<[u8]>::from(position_after_texcoord()));
        let reads = Cell::new(0);
        let load = |s: &Shader, q: bool, fallback: bool| {
            s.dxil_bytes_with(q, fallback, &|container, q| {
                assert!(fallback && !q);
                assert_eq!(container, b"source");
                reads.set(reads.get() + 1);
                probe(container, q)
            })
        };
        let registers = |pixel: &Arc<Shader>, fallback, source| {
            let stages = [(&first, visibility, false), (pixel, D3D12_SHADER_VISIBILITY_PIXEL, false)];
            let dxils = host::stage_dxils(&stages, fallback, Some(source), &load);
            (
                position_register(dxils[0].as_deref().unwrap(), FourCC::OSG1),
                position_register(dxils[1].as_deref().unwrap(), FourCC::ISG1),
            )
        };
        let (pixel, source) = quad_mask_stage(&first, false, &load).unwrap();
        assert_eq!(registers(&pixel, false, source.clone()), (0, 0));
        // Historical retry: switch the first stage, but still generate the
        // pixel program from the replacement's output signature.
        assert_eq!(registers(&pixel, true, source), (1, 0));
        assert_eq!(first.shed_unreplaced_if_safe_with(true, &probe), Some(140));
        let (retried, selected) = quad_mask_stage(&first, true, &load).unwrap();
        assert_eq!(registers(&retried, true, selected.clone()), (1, 1));
        assert_eq!(reads.get(), 1);
        assert_eq!(registers(&pixel, false, selected), (0, 0));
        assert!(first.unreplaced_translated().unwrap().dxil.lock().unwrap().is_none());
        rebalance(first.translated().unwrap());
        rebalance(first.unreplaced_translated().unwrap());
    }
}

#[test]
fn generated_pixel_reuses_one_shed_read_in_the_same_build_only() {
    let _fixture = DXIL_FIXTURES.lock().unwrap_or_else(|e| e.into_inner());
    let bytes = position_output();
    for (stage, kind, visibility) in [
        ("vertex", larp_shader::HwStage::Vs, D3D12_SHADER_VISIBILITY_VERTEX),
        ("mesh", larp_shader::HwStage::Ms, D3D12_SHADER_VISIBILITY_MESH),
    ] {
        let mut t = translated(bytes.clone(), false);
        t.host.stage = kind;
        let first = Arc::new(shader(stage, b"source", Some(t), None));
        let probe = |_: &[u8], _: bool| Some(Arc::<[u8]>::from(bytes.as_slice()));
        assert_eq!(first.shed_dxil_if_safe_with(false, true, &probe), Some(96));
        let reads = Cell::new(0);
        let load = |s: &Shader, q: bool, fallback: bool| {
            assert!(!q && !fallback);
            s.dxil_bytes_with(q, fallback, &|container, q| {
                assert_eq!(container, b"source");
                reads.set(reads.get() + 1);
                probe(container, q)
            })
        };
        let (pixel, source) = quad_mask_stage(&first, false, &load).unwrap();
        let original = Arc::downgrade(&source.bytes);
        let stages = [(&first, visibility, false), (&pixel, D3D12_SHADER_VISIBILITY_PIXEL, false)];
        let reuse = host::stage_dxils(&stages, false, Some(source), &load);
        assert_eq!(reads.get(), 1);
        assert!(Arc::ptr_eq(reuse[0].as_ref().unwrap(), &original.upgrade().unwrap()));
        let generated = larp_shader::Container::parse(reuse[1].as_deref().unwrap()).unwrap();
        assert!(generated.part(larp_shader::FourCC::DXIL).is_some());
        // Before reuse, gathering stages fetched the same first bytes again.
        let again = host::stage_dxils(&stages, false, None, &load);
        assert_eq!(reads.get(), 2);
        assert_eq!(reuse, again);
        assert!(Arc::ptr_eq(reuse[1].as_ref().unwrap(), again[1].as_ref().unwrap()));
        drop(reuse);
        assert!(original.upgrade().is_none());
        assert!(first.translated().unwrap().dxil.lock().unwrap().is_none());
    }
}

#[test]
fn quad_source_does_not_override_fallback_other_shaders_or_load_failures() {
    let _fixture = DXIL_FIXTURES.lock().unwrap_or_else(|e| e.into_inner());
    let mut replacement = translated(position_output(), true);
    replacement.host.stage = larp_shader::HwStage::Vs;
    let first = Arc::new(shader("vertex", b"first", Some(replacement), None));
    let mut fallback = translated(vec![3], false);
    fallback.host.stage = larp_shader::HwStage::Vs;
    assert!(first.unreplaced.set(Some(fallback)).is_ok());
    let (pixel, source) = quad_mask_stage(&first, false, Shader::dxil_bytes).unwrap();
    assert!(quad_mask_stage(&first, true, Shader::dxil_bytes).is_none());
    let stages = [
        (&first, D3D12_SHADER_VISIBILITY_VERTEX, false),
        (&pixel, D3D12_SHADER_VISIBILITY_PIXEL, false),
    ];
    let supplied = || Some(source.clone());
    let retry = host::stage_dxils(&stages, true, supplied(), Shader::dxil_bytes);
    assert_eq!(retry[0].as_deref(), Some(&[3u8][..]));
    assert_eq!(retry, host::stage_dxils(&stages, true, None, Shader::dxil_bytes));
    let missing = host::stage_dxils(&stages, false, supplied(), |s, _, _| {
        assert!(std::ptr::eq(s, pixel.as_ref()));
        None
    });
    assert!(missing[1].is_none());
    let other = Arc::new(shader("vertex", b"different", None, None));
    assert_eq!(first.hash, other.hash); // deliberately identical abbreviated hashes
    let wrong = Some(QuadSource { first: &other, fallback: false, bytes: Arc::from(&[9u8][..]) });
    let normal = host::stage_dxils(&stages, false, wrong, Shader::dxil_bytes);
    assert!(Arc::ptr_eq(normal[0].as_ref().unwrap(), &source.bytes));
    assert!(quad_mask_stage(&first, false, |_, _, _| None).is_none());
    assert!(quad_mask_stage(&first, false, |_, _, _| Some(Arc::from(&[0u8][..]))).is_none());
    let mut no_position = position_output();
    no_position[64] = 0; // semantic becomes a user value
    assert!(quad_mask_stage(&first, false, |_, _, _| Some(Arc::from(no_position))).is_none());
    rebalance(first.translated().unwrap());
    rebalance(first.unreplaced_translated().unwrap());
}
