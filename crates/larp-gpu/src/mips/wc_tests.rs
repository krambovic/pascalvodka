//! Byte parity and an opt-in D3D12 WC A/B for larpcity/larp #6555.
use super::*;

fn part(offset: usize, pitch: usize, depth: u32) -> (u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
    (0, D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
        Offset: offset as u64,
        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
            RowPitch: pitch as u32,
            Depth: depth,
            ..Default::default()
        },
    })
}

fn pattern(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8).collect()
}

#[test]
fn upload_rows_keep_slice_order_and_exclude_padding() {
    let source = pattern(2048 + 31);
    let aligned = &source[source.as_ptr().align_offset(32)..][..2048];
    // Shift the mapping, the first or the second cut, or just the pitch.
    // Alignment is that of each effective address, not the offset alone.
    for (shift, high, low, pitch, aligned_rows) in [
        (0, 1024, 32, 96, true),
        (1, 1024, 32, 96, false),
        (0, 1025, 32, 96, false),
        (0, 1024, 33, 96, false),
        (0, 1024, 32, 97, false),
        (1, 1023, 31, 96, true),
    ] {
        let data = &aligned[shift..];
        let parts = [part(high, pitch, 2), part(low, pitch, 1)];
        for width in [1, 31, 32, 49, 63, 64, 81, 96] {
            let starts = [high, high + pitch, high + 2 * pitch, high + 3 * pitch, low, low + pitch];
            let expected: Vec<u8> = starts.iter().flat_map(|&i| &data[i..i + width]).copied().collect();
            #[cfg(target_arch = "x86_64")]
            assert_eq!(
                streamable(data.as_ptr(), &parts, width),
                aligned_rows && width >= 32 && std::arch::is_x86_feature_detected!("avx2")
            );
            #[cfg(not(target_arch = "x86_64"))]
            let _ = aligned_rows;
            // SAFETY: all source bytes including both slices are initialized.
            let packed = unsafe {
                pack_rows::<true>(data.as_ptr(), data.len() as u64, &parts, 2, width as u32)
            }.unwrap();
            assert_eq!(packed.as_ref(), expected, "base+{shift}, {high}/{low}, {pitch}, {width}");
        }
    }
}

#[test]
fn upload_validates_every_part_before_streaming() {
    let source = pattern(512 + 31);
    let data = &source[source.as_ptr().align_offset(32)..][..512];
    let read = |last, rows, width| {
        let parts = [part(0, 128, 1), last];
        // SAFETY: the entire mapping is immutable and initialized. The
        // checked packer must reject footprints extending past that mapping.
        unsafe { pack_rows::<true>(data.as_ptr(), 512, &parts, rows, width) }
    };
    assert_eq!(read(part(320, 128, 1), 2, 64).unwrap().len(), 256);
    assert!(read(part(320, 128, 1), 2, 65).is_none());
    assert!(read(part(320, 32, 1), 1, 33).is_none());
    assert!(read(part(320, 128, 0), 1, 64).is_none());
    assert!(read(part(usize::MAX - 31, 128, 1), 2, 64).is_none());
    assert!(read(part(320, 128, 1), 0, 64).is_none());
    assert!(read(part(320, 128, 1), 1, 0).is_none());
    // Overflow within the first (otherwise aligned) footprint.
    let huge = [part(0, 128, u32::MAX)];
    // SAFETY: the same initialized mapping, rejected before the first load.
    assert!(unsafe { pack_rows::<true>(data.as_ptr(), 512, &huge, u32::MAX, 64) }.is_none());
}

#[test]
fn upload_large_shared_cut_matches_cached_readback() {
    const ROWS: u32 = 256;
    const SIZE: usize = 65536 + 2 * ROWS as usize * 4096;
    let source = pattern(SIZE + 31);
    let data = &source[source.as_ptr().align_offset(32)..][..SIZE];
    let parts = [part(65536, 4096, 2)];
    for width in [4016, 4096] {
        // SAFETY: both full slices fit in this initialized mapping.
        let (actual, expected) = unsafe {
            (
                pack_rows::<true>(data.as_ptr(), SIZE as u64, &parts, ROWS, width).unwrap(),
                tight(data.as_ptr(), SIZE as u64, &parts, ROWS, width).unwrap(),
            )
        };
        assert_eq!(actual.len(), 2 * ROWS as usize * width as usize);
        assert!(actual == expected, "width {width}");
    }
}

// CPU wall time for the production packers, not GPU time or a frame-rate result.
#[cfg(all(target_arch = "x86_64", target_os = "windows"))]
#[test]
#[ignore = "requires an AVX2 CPU and a GTX 1070; run optimized with --nocapture"]
fn gtx1070_upload_read_abba() {
    use std::time::Instant;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIFactory4};

    assert!(std::arch::is_x86_feature_detected!("avx2"));
    const OFFSET: usize = 65536;
    const SIZE: usize = OFFSET + 4096 * 256;
    let source = pattern(SIZE);
    // SAFETY: a private upload buffer with no submissions or resource reuse.
    let (device, buffer, base) = unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter = (0..)
            .map_while(|i| factory.EnumAdapters1(i).ok())
            .find(|a| a.GetDesc1().is_ok_and(|d| (d.VendorId, d.DeviceId) == (0x10de, 0x1b81)))
            .expect("requires 10de:1b81");
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        assert_eq!(
            device.GetCustomHeapProperties(1, D3D12_HEAP_TYPE_UPLOAD).CPUPageProperty,
            D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE
        );
        let mut buffer: Option<ID3D12Resource> = None;
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Flags: D3D12_RESOURCE_FLAG_NONE,
                ..crate::poolheap::buffer_desc(SIZE as u64)
            },
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
            &mut buffer,
        ).unwrap();
        let buffer = buffer.unwrap();
        let mut ptr = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut ptr)).unwrap();
        assert!(!ptr.is_null());
        let base = ptr.cast::<u8>();
        std::ptr::copy_nonoverlapping(source.as_ptr(), base, SIZE);
        std::arch::x86_64::_mm_mfence();
        (device, buffer, base.cast_const())
    };
    for (pitch, width, rows) in [(256, 32, 8), (256, 240, 512), (4096, 4016, 256), (4096, 4096, 256)] {
        let parts = [part(OFFSET, pitch, 1)];
        assert!(streamable(base, &parts, width));
        let expected: Vec<u8> = source[OFFSET..].chunks_exact(pitch).take(rows)
            .flat_map(|row| &row[..width]).copied().collect();
        let mut ns = [Vec::new(), Vec::new()];
        for round in 0..=50 {
            for upload in [false, true, true, false] {
                let start = Instant::now();
                // SAFETY: the live WC mapping remains initialized and immutable.
                let packed = unsafe {
                    if upload {
                        pack_rows::<true>(base, SIZE as u64, &parts, rows as u32, width as u32)
                    } else {
                        tight(base, SIZE as u64, &parts, rows as u32, width as u32)
                    }
                }.unwrap();
                let elapsed = start.elapsed().as_nanos();
                assert!(packed.as_ref() == expected.as_slice(), "wrong output: {upload}, {width}");
                if round != 0 {
                    ns[usize::from(upload)].push(elapsed);
                }
            }
        }
        let digest = blake3::hash(&expected);
        for (name, mut samples) in ["memcpy", "avx2"].into_iter().zip(ns) {
            samples.sort_unstable();
            eprintln!(
                "10de:1b81 WC {width}x{rows} pitch={pitch} {digest} {name} n=100 p50/p95/p99 ns={}/{}/{}",
                samples[49], samples[94], samples[98]
            );
        }
    }
    // SAFETY: all packed outputs own their bytes. No reads remain.
    unsafe {
        buffer.Unmap(0, None);
        device.GetDeviceRemovedReason().unwrap();
    }
}
