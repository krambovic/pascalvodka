use super::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;

// Two slices of 65x3 RGBA8. The 260-byte first row has a 512-byte pitch;
// subsequent levels fit a 256-byte pitch. Only the next start is aligned.
fn input() -> (Vec<DetilePart>, u64) {
    let mut parts = Vec::new();
    let mut total = 0u64;
    for level in 0..4 {
        let width = 65u32 >> level;
        let rows = (3u32 >> level).max(1);
        let pitch = (width * 4).next_multiple_of(256);
        let row = u64::from(width * 4);
        let span = u64::from(rows - 1) * u64::from(pitch) + row;
        for slice in 0..2 {
            let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: total.next_multiple_of(512),
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    Width: width, Height: rows, Depth: 1, RowPitch: pitch,
                },
            };
            parts.push((level, slice, slice * 4 + level, fp, rows, row, span));
            total = fp.Offset + span;
        }
    }
    (parts, total)
}

#[test]
fn cpu_only_and_hash_checks_skip_gpu_preparation() {
    let (source, total) = input();
    for flags in 0..8 {
        let (gpu, cpu, hashes) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
        if flags == 1 { continue; }
        let mut parts = source.clone();
        let buffer = (parts.as_ptr(), parts.capacity());
        let size = retain_cpu_parts(&mut parts, total, gpu, cpu, hashes, |_| panic!("unexpected GPU attempt"));
        assert_eq!(size, total);
        assert_eq!(parts, source);
        assert_eq!((parts.as_ptr(), parts.capacity()), buffer);
    }
    let mut empty = Vec::new();
    assert_eq!(retain_cpu_parts(&mut empty, 0, true, false, false, |_| unreachable!()), 0);
}

#[test]
fn detile_selection_preserves_original_visits_and_reuses_the_cpu_buffer() {
    let (source, total) = input();
    for mask in 0u32..256 {
        // The previous two-pass approach: select first, then repack.
        let mut expected: Vec<_> = source.iter().copied().filter(|p| mask & (1 << p.2) == 0).collect();
        let mut end = 0u64;
        for p in &mut expected {
            p.3.Offset = end.div_ceil(512) * 512;
            end = p.3.Offset + p.6;
        }
        let mut parts = source.clone();
        let buffer = (parts.as_ptr(), parts.capacity());
        let mut visits = 0;
        let size = retain_cpu_parts(&mut parts, total, true, false, false, |p| {
            assert_eq!(p, &source[visits]);
            visits += 1;
            mask & (1 << p.2) != 0
        });
        assert_eq!(visits, source.len());
        assert_eq!(size, end, "mask {mask:#x}");
        assert_eq!(parts, expected, "mask {mask:#x}");
        assert_eq!((parts.as_ptr(), parts.capacity()), buffer);
    }
}
