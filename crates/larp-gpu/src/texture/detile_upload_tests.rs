use super::{Part, detile_into};
use larp_formats::texture::{Desc, Dimension, Layout, Swizzle};
use windows::Win32::Graphics::Direct3D12::{D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_SUBRESOURCE_FOOTPRINT};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC3_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM};

const ARRAY: Desc = Desc {
    dimension: Dimension::Tex2d,
    width: 960,
    height: 960,
    depth: 2,
    mips: 2,
    element_bytes: 4,
    block: 1,
    samples: 1,
    swizzle: Swizzle::SW_4KB_S,
};

fn part(mip: u32, slice: u32, offset: u64, [width, height, depth]: [u32; 3], pitch: u32) -> Part {
    Part {
        mip,
        slice,
        rows: height,
        footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: offset,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                Width: width,
                Height: height,
                Depth: depth,
                RowPitch: pitch,
            },
        },
    }
}

// Mark every row's last byte via the independent tiled address calculation.
// The pointer already includes the arena offset; all part offsets are relative.
fn verify(layout: &Layout, parts: &[Part], total: u64) {
    const BASE: usize = 512;
    let mut tiled = vec![0x31; layout.size as usize];
    let mut upload = vec![0xee; BASE + total as usize + 512];
    let mut expected = upload.clone();
    for p in parts {
        let m = &layout.mips[p.mip as usize];
        let n = layout.desc.element_bytes as usize;
        let pitch = p.footprint.Footprint.RowPitch as usize;
        for z in 0..m.depth {
            for y in 0..m.height {
                let marker = 0x80 | ((y + z * 17 + p.slice * 31 + p.mip * 7) % 64) as u8;
                let at = layout.offset(p.mip, m.width - 1, y, p.slice + z).unwrap() as usize;
                tiled[at + n - 1] = marker;
                let start = BASE + p.footprint.Offset as usize + (z * p.rows + y) as usize * pitch;
                let end = start + m.width as usize * n;
                expected[start..end].fill(0x31);
                expected[end - 1] = marker;
            }
        }
    }
    for group in parts.chunks(layout.desc.mips as usize) {
        assert!(detile_into(layout, &tiled, upload[BASE..].as_mut_ptr(), total, group));
    }
    assert_eq!(upload.iter().zip(&expected).position(|(a, b)| a != b), None);
}

#[test]
fn two_layers_and_mips_end_at_the_last_active_byte() {
    let layout = Layout::new(&ARRAY).unwrap();
    // Mip-major placement, detiled one slice at a time as in mips::detile.
    let parts = [
        part(0, 0, 0, [960, 960, 1], 3840),
        part(1, 0, 7_372_800, [480, 480, 1], 2048),
        part(0, 1, 3_686_400, [960, 960, 1], 3840),
        part(1, 1, 8_355_840, [480, 480, 1], 2048),
    ];
    let total = 9_338_752;
    assert_eq!(parts[1].upload_range(&layout, total), Some(7_372_800..8_355_712));
    assert_eq!(parts[3].upload_range(&layout, total), Some(8_355_840..9_338_752));
    assert_eq!(parts[3].upload_range(&layout, total - 1), None);
    verify(&layout, &parts, total);
}

#[test]
fn volume_preserves_depth_stride_with_or_without_final_padding() {
    let layout = Layout::new(&Desc {
        dimension: Dimension::Tex3d, width: 65, height: 3, mips: 1, swizzle: Swizzle::LINEAR, ..ARRAY
    }).unwrap();
    let p = part(0, 0, 512, [65, 3, 2], 512);
    for total in [3332, 3584] {
        assert_eq!(p.upload_range(&layout, total), Some(512..3332));
        verify(&layout, std::slice::from_ref(&p), total);
    }
}

#[test]
fn compressed_mips_count_block_rows_not_texel_rows() {
    let layout = Layout::new(&Desc { width: 68, height: 8, depth: 1, mips: 1, block: 4, element_bytes: 16, ..ARRAY }).unwrap();
    let mut p = part(0, 0, 0, [68, 8, 1], 512);
    p.footprint.Footprint.Format = DXGI_FORMAT_BC3_UNORM;
    p.rows = 2;
    assert_eq!(p.upload_range(&layout, 784), Some(0..784));
    verify(&layout, &[p], 784);
}

#[test]
fn short_cut_rejects_the_group_before_writing_any_part() {
    let layout = Layout::new(&Desc { width: 65, height: 3, mips: 1, ..ARRAY }).unwrap();
    let tiled = vec![0x31; layout.size as usize];
    let parts = [part(0, 0, 0, [65, 3, 1], 512), part(0, 1, 1536, [65, 3, 1], 512)];
    let mut upload = [0xee; 3072];
    assert!(!detile_into(&layout, &tiled, upload.as_mut_ptr(), 2819, &parts));
    assert_eq!(upload, [0xee; 3072]);
}

#[test]
fn invalid_placements_are_rejected_without_mapping_memory() {
    let layout = Layout::new(&ARRAY).unwrap();
    for p in [
        part(0, 0, u64::MAX - 512, [960, 960, 1], 3840),
        part(0, 0, 0, [960, 960, 1], 3584),
        part(0, 0, 0, [960, 959, 1], 3840),
        part(0, 0, 0, [960, 960, 0], 3840),
    ] {
        assert_eq!(p.upload_range(&layout, u64::MAX), None);
    }
}
