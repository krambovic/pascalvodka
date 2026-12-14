use super::{detile_layout, place};
use larp_formats::texture::{Desc, Dimension, Layout, Swizzle};

const ARRAY: Desc = Desc {
    dimension: Dimension::Tex2d,
    width: 65,
    height: 17,
    depth: 6,
    mips: 7,
    element_bytes: 4,
    block: 1,
    samples: 1,
    swizzle: Swizzle::LINEAR,
};

fn rows(layout: &Layout, bytes: &[u8], mip: u32, slice: u32) -> Vec<u8> {
    let m = &layout.mips[mip as usize];
    let pitch = (m.width as usize * layout.desc.element_bytes as usize).next_multiple_of(256);
    let stride = pitch * m.height as usize;
    let mut out = vec![0xa5; stride * m.depth as usize];
    layout.detile(bytes, mip, slice, &mut out, pitch, stride).unwrap();
    out
}

#[test]
fn whole_slices_share_the_original_mip_vector() {
    let layout = Layout::new(&ARRAY).unwrap();
    for slice in 0..layout.slices {
        let (r, index) = detile_layout(&layout, true, slice, 0, layout.size, &[(0, slice)], 0);
        assert_eq!(index, slice);
        assert_eq!(r.mips.as_ptr(), layout.mips.as_ptr());
        assert!(std::ptr::eq(r.as_ref(), &layout));
    }
}

#[test]
fn whole_rows_match_the_old_clone_including_padding() {
    for desc in [
        ARRAY,
        Desc { swizzle: Swizzle::SW_4KB_S, ..ARRAY },
        Desc { block: 4, element_bytes: 16, swizzle: Swizzle::SW_64KB_S, ..ARRAY },
        Desc { dimension: Dimension::Tex3d, depth: 3, swizzle: Swizzle::SW_64KB_S, ..ARRAY },
    ] {
        let layout = Layout::new(&desc).unwrap();
        let bytes: Vec<_> = (0..layout.size + 16).map(|i| (i % 251) as u8).collect();
        let slices = if desc.dimension == Dimension::Tex3d { 1 } else { layout.slices };
        let shift = 2;
        for slice in 0..slices {
            let pieces: Vec<_> = (0..desc.mips).map(|m| (m + shift, slice)).collect();
            let (r, index) = detile_layout(&layout, true, slice, 0, bytes.len() as u64, &pieces, shift);
            let old = layout.clone();
            for mip in 0..desc.mips {
                assert_eq!(rows(&r, &bytes, mip, index), rows(&old, &bytes, mip, slice));
            }
        }
    }
}

#[test]
fn partial_image_still_rebases_only_the_requested_mips() {
    let layout = Layout::new(&ARRAY).unwrap();
    let original = layout.clone();
    let bytes: Vec<_> = (0..layout.size).map(|i| (i % 251) as u8).collect();
    let slice = 3;
    let start = place(&layout, 2, slice).0;
    let (middle, end) = place(&layout, 1, slice);
    let part = &bytes[start as usize..end as usize];
    for shift in [0, 2] {
        let pieces = [(1 + shift, slice), (2 + shift, slice)];
        let (r, index) = detile_layout(&layout, false, slice, start, end - start, &pieces, shift);
        assert_eq!((index, r.slices, r.size, r.slice_size), (0, 1, end - start, end - start));
        assert_ne!(r.mips.as_ptr(), layout.mips.as_ptr());
        for (i, mip) in r.mips.iter().enumerate() {
            assert_eq!(mip.offset, if i == 1 { middle - start } else { 0 });
        }
        for mip in [1, 2] {
            assert_eq!(rows(&r, part, mip, index), rows(&original, &bytes, mip, slice));
        }
    }
    assert_eq!(layout, original);
}
