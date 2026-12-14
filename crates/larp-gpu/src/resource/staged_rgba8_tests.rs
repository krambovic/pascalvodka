use super::PlacedFootprint;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

const PITCH: usize = 272;
const REGION: [u32; 6] = [3, 1, 0, 6, 3, 1];

fn shape() -> (PlacedFootprint, D3D12_RESOURCE_DESC) {
    let dst = PlacedFootprint { offset: 0, format: 28, width: 65, height: 3, depth: 1, row_pitch: PITCH as u32 };
    let src = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 65,
        Height: 3,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    (dst, src)
}

#[test]
fn staged_rgba8_region_keeps_guest_pitch_and_checks_the_source_mip() {
    let (dst, mut src) = shape();
    let full = dst.host_rows().unwrap();
    assert_eq!(full.1, [1536, 260, 3, 272]);
    assert_eq!(dst.staged_rgba8_rows(&src, 0, None), Some(full));
    let (fp, rows) = dst.staged_rgba8_rows(&src, 0, Some(REGION)).unwrap();
    assert_eq!((fp.width, fp.height, fp.depth, fp.row_pitch), (3, 2, 1, 256));
    assert_eq!(rows, [512, 12, 2, 272]);
    for bad in [
        [0, 0, 1, 3, 1, 2], [0, 0, 0, 3, 1, 2], [0, 0, 0, 66, 1, 1], [1, 1, 0, 2, 4, 1],
        [2, 1, 0, 2, 2, 1], [4, 0, 0, 3, 2, 1],
    ] {
        assert!(dst.staged_rgba8_rows(&src, 0, Some(bad)).is_none());
    }
    let narrow = PlacedFootprint { width: 2, ..dst };
    assert!(narrow.staged_rgba8_rows(&src, 0, Some(REGION)).is_none());
    src.MipLevels = 2;
    src.DepthOrArraySize = 2;
    assert_eq!(dst.staged_rgba8_rows(&src, 3, None).unwrap().1, [256, 128, 1, 272]);
    assert!(dst.staged_rgba8_rows(&src, 3, Some(REGION)).is_none());
    assert!(dst.staged_rgba8_rows(&src, 4, None).is_none());
    assert!(!(PlacedFootprint { format: 71, ..dst }).rgba8_2d());
    assert!(!(PlacedFootprint { depth: 2, ..dst }).rgba8_2d());
    src.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D;
    assert_eq!(dst.staged_rgba8_rows(&src, 0, Some(REGION)), Some(full));
}

#[test]
fn staged_bgra8_unorm_region_leaves_the_other_texels_alone() {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

    let (mut dst, mut src) = shape();
    src.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
    dst.format = src.Format.0 as u32;
    let full = dst.host_rows().unwrap();
    assert_eq!(full.1, [1536, 260, 3, 272]);
    assert_eq!(dst.staged_rgba8_rows(&src, 0, None), Some(full));

    let (fp, plan) = dst.staged_rgba8_rows(&src, 0, Some(REGION)).unwrap();
    let [_, row, rows, pitch] = plan;
    // The full plan lands 780 bytes. The box replaces only 24, starting
    // at the destination origin even though the source starts at (3, 1).
    assert_eq!((plan, row * rows), ([512, 12, 2, 272], 24));
    assert!(dst.rgba8_2d()); // The recording path must select the region helper.
    assert_eq!((fp.format, fp.width, fp.height, fp.depth, fp.row_pitch), (87, 3, 2, 1, 256));
    let spans: Vec<_> = (0..rows).map(|y| y * pitch..y * pitch + row).collect();
    assert_eq!(spans, [0..12, 272..284]);

    // Slice 1, mip 1 is 32x1 even without a source box.
    src.MipLevels = 2;
    src.DepthOrArraySize = 2;
    assert_eq!(dst.staged_rgba8_rows(&src, 3, None).unwrap().1, [256, 128, 1, 272]);
}

#[test]
fn staged_byte_color_regions_stay_within_their_copy_family() {
    let (base, mut src) = shape();
    let rgba = [27, 28, 29, 30, 31, 32];
    let bgra = [87, 90, 91];
    let other = [0, 71, 88, 89, 92, 93];
    for format in other {
        assert!(!(PlacedFootprint { format, ..base }).rgba8_2d());
    }
    for group in [&rgba[..], &bgra[..]] {
        for &format in group {
            let dst = PlacedFootprint { format, ..base };
            assert!(dst.rgba8_2d());
            let full = dst.host_rows().unwrap();
            for source in rgba.into_iter().chain(bgra).chain(other) {
                src.Format.0 = source as i32;
                let (fp, plan) = dst.staged_rgba8_rows(&src, 0, Some(REGION)).unwrap();
                if group.contains(&source) {
                    assert_eq!((fp.format, plan), (format, [512, 12, 2, 272]));
                } else {
                    // Out of scope: retain the original layout, not a format conversion.
                    assert_eq!((fp, plan), full);
                }
            }
            src.Format.0 = format as i32;
            src.SampleDesc.Count = 2;
            assert_eq!(dst.staged_rgba8_rows(&src, 0, Some(REGION)), Some(full));
            src.SampleDesc.Count = 1;
        }
    }
}

#[test]
#[ignore = "requires an isolated hardware D3D12 process with enhanced barriers"]
fn staged_rgba8_partial_copy_preserves_earlier_rows_on_hardware() {
    check_staged_byte_color_copy(DXGI_FORMAT_R8G8B8A8_UNORM);
}

#[test]
#[ignore = "requires an isolated hardware D3D12 process with enhanced barriers"]
fn staged_bgra8_unorm_partial_copy_preserves_earlier_rows_on_hardware() {
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    check_staged_byte_color_copy(DXGI_FORMAT_B8G8R8A8_UNORM);
}

#[test]
#[ignore = "requires an isolated hardware D3D12 process with enhanced barriers"]
fn staged_bgra8_typeless_to_srgb_partial_copy_preserves_earlier_rows_on_hardware() {
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB};
    check_staged_byte_color_pair(DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB);
}

fn check_staged_byte_color_copy(format: DXGI_FORMAT) {
    check_staged_byte_color_pair(format, format);
}

fn check_staged_byte_color_pair(source: DXGI_FORMAT, destination: DXGI_FORMAT) {
    use crate::host::wait_test_support::adapter_name;
    use crate::hostmem::Pool;
    use std::mem::ManuallyDrop;
    use std::time::{Duration, Instant};
    use windows::core::Interface;

    assert!(matches!((source.0, destination.0), (28, 28) | (87, 87) | (90, 91)));
    let host = crate::host::host().expect("D3D12 host");
    eprintln!("D3D12 adapter: {}", adapter_name(host));
    let (mut dst, mut src) = shape();
    src.Format = source;
    dst.format = destination.0 as u32;
    assert!(dst.rgba8_2d());
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: private device resources; the queue has one producer.
    let (queue, fence): (ID3D12CommandQueue, ID3D12Fence) = unsafe {
        host.device.CreateCommittedResource(
            &heap, D3D12_HEAP_FLAG_NONE, &src, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture,
        ).unwrap();
        (
            host.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
            }).unwrap(),
            host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
        )
    };
    let texture = texture.unwrap();
    let mut image = [0xccu8; 1536];
    for y in 0..3 {
        for x in 0..260 {
            image[y * 512 + x] = ((73 * y + x) % 251) as u8;
        }
    }
    let (upload, ptr) = host.upload_buffer(Pool::Upload, image.len() as u64).unwrap();
    // SAFETY: fresh mapped allocation of image.len() bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(image.as_ptr(), ptr, image.len());
        upload.Unmap(0, None);
    }
    let tex = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed pointer; texture retained until completion.
        pResource: unsafe { std::mem::transmute_copy(&texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let placed = |buffer: &ID3D12Resource, fp: PlacedFootprint| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: upload or a list's own deferred readback, both kept live.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: DXGI_FORMAT(fp.format as i32), Width: fp.width, Height: fp.height,
                    Depth: fp.depth, RowPitch: fp.row_pitch,
                },
            },
        },
    };
    let mut guest = vec![0x7eu8; 16 + 3 * PITCH + 16];
    let target = guest.as_mut_ptr().wrapping_add(16);
    let mut expected = guest.clone();
    let mut lists = Vec::new();
    for region in [None, Some(REGION)] {
        let list = host.new_list().unwrap();
        let (fp, [size, row, rows, pitch]) = dst.staged_rgba8_rows(&src, 0, region).unwrap();
        let plan: (u32, u32, u32, [u64; 4]) = if region.is_some() {
            (3, 2, 256, [512, 12, 2, 272])
        } else {
            (65, 3, 512, [1536, 260, 3, 272])
        };
        assert_eq!((fp.format, fp.offset, fp.depth), (dst.format, 0, 1));
        assert_eq!((fp.width, fp.height, fp.row_pitch, [size, row, rows, pitch]), plan);
        assert_eq!(row * rows, if region.is_some() { 24 } else { 780 });
        let buffer = host.read_back_buffer(Pool::ReadBack, size).unwrap();
        // SAFETY: both copies fit their footprints. The second list uses
        // the texture left in COPY_SOURCE by the first, on the same queue.
        unsafe {
            if region.is_none() {
                // Upload in the texture's own format. The readback below
                // uses the destination footprint, including 91 for 90 -> 91.
                let upload_fp = PlacedFootprint { format: src.Format.0 as u32, ..fp };
                list.list.CopyTextureRegion(&tex, 0, 0, 0, &placed(&upload, upload_fp), None);
                list.list.ResourceBarrier(&[crate::host::transition(
                    &texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
            }
            let area = region.as_ref().map(|b| std::ptr::from_ref(b).cast::<D3D12_BOX>());
            list.list.CopyTextureRegion(&placed(&buffer, fp), 0, 0, 0, &tex, area);
        }
        list.defer_read_back(buffer, target, [row as usize, rows as usize, pitch as usize]);
        list.close();
        lists.push(list);
    }
    let commands: Vec<Option<ID3D12CommandList>> = lists.iter().map(|l| Some(l.list.cast().unwrap())).collect();
    // A failed signal or timeout must not free a live allocator or resource.
    let flight = ManuallyDrop::new((queue, fence, commands, lists, texture, upload));
    let (queue, fence, commands, ..) = &*flight;
    let deadline = Instant::now() + Duration::from_secs(10);
    // SAFETY: one bounded batch; flight holds all command-list dependencies.
    unsafe {
        queue.ExecuteCommandLists(commands);
        queue.Signal(fence, 1).unwrap();
        loop {
            let done = fence.GetCompletedValue();
            assert!(done <= 1 && Instant::now() < deadline, "readback fence at {done}");
            if done == 1 { break; }
            std::thread::sleep(Duration::from_millis(1));
        }
        host.device.GetDeviceRemovedReason().unwrap();
    }
    let lists = ManuallyDrop::into_inner(flight).3;
    assert_eq!(guest, expected, "no delivery until CPU landing");
    for i in [0, 1, 0, 1] {
        let (start, width, height) = if i == 0 { (0, 260, 3) } else { (512 + 12, 12, 2) };
        for y in 0..height {
            let from = start + y * 512;
            let to = 16 + y * PITCH;
            expected[to..to + width].copy_from_slice(&image[from..from + width]);
        }
        lists[i].land_readbacks_for_test();
        assert_eq!(guest, expected, "all rows, padding and both guards after list {i}");
    }
    eprintln!(
        "DXGI {} -> {}: 65x3 then 3x2 at (3,1), repeated; pitch 512/256 -> 272; all 848 bytes matched",
        source.0, destination.0,
    );
}
