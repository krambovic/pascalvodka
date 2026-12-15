//! Synthetic colour textures only. No swap chain, assets or presentation.
use super::*;
use crate::host::{Host, HostList, offline_host, transition, wait_test_support::adapter_name};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const WIDTH: u32 = 61;
const HEIGHT: u32 = 7;

fn texture(memory: &mut [u8], format: DXGI_FORMAT, flags: u32) -> Held {
    let desc = ResourceDesc {
        dimension: 3, alignment: 0, width: WIDTH.into(), height: HEIGHT, depth_or_array_size: 1,
        mip_levels: 1, format: format.0 as u32, sample_count: 1, sample_quality: 0, layout: 0, flags,
    };
    let mut out = std::ptr::null();
    let hr = create_at_address(
        std::ptr::null(), memory.as_mut_ptr() as u64, &desc, crate::barriers::LAYOUT_COMMON,
        std::ptr::null(), &RESOURCE_IIDS[0], &mut out,
    );
    assert_eq!(hr, S_OK);
    assert!(!out.is_null());
    if flags == 0 {
        resource(out).host.placed.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    Held(out)
}

fn footprint_for(host: &Host, texture: &ID3D12Resource) -> (D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u64) {
    let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut bytes = 0;
    // SAFETY: the textures each have one subresource and the output is sized for one.
    unsafe {
        host.device.GetCopyableFootprints(&texture.GetDesc(), 0, 1, 0, Some(&mut fp), None, None, Some(&mut bytes));
    }
    assert!(bytes >= u64::from(WIDTH * HEIGHT * 4) && bytes <= 1 << 16);
    (fp, bytes)
}

fn fill(host: &Host, list: &HostList, target: This, previous: D3D12_RESOURCE_STATES, tag: u8) -> Vec<u8> {
    let copy = host_copy(target).unwrap();
    let (fp, bytes) = footprint_for(host, &copy.texture);
    let (upload, mapped) = host.upload_buffer(crate::hostmem::Pool::Upload, bytes).unwrap();
    let mut expected = Vec::new();
    list.uses(target, &copy, D3D12_RESOURCE_STATE_COPY_DEST.0 as u32);
    list.keep(&upload);
    // SAFETY: the device provided the footprint, the row writes are within it,
    // and the list retains the source and destination through its fence.
    unsafe {
        for y in 0..HEIGHT {
            for x in 0..WIDTH * 4 {
                let byte = tag.wrapping_add((y * 13 + x) as u8);
                mapped.add((y * fp.Footprint.RowPitch + x) as usize).write(byte);
                expected.push(byte);
            }
        }
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&upload),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&copy.texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        list.list.ResourceBarrier(&[transition(&copy.texture, previous, D3D12_RESOURCE_STATE_COPY_DEST)]);
        list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        list.list.ResourceBarrier(&[transition(&copy.texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_GENERIC_READ)]);
    }
    expected
}

#[test]
#[ignore = "requires isolated D3D12 texture uploads and readbacks"]
fn both_alias_paths_refresh_after_intervening_reads() {
    let _guard = crate::queue::QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let host = offline_host().expect("D3D12 device");
    println!("D3D12 adapter: {}", adapter_name(host));
    let mut memory = vec![0u8; 1 << 16];
    let source = texture(&mut memory, DXGI_FORMAT_R8G8B8A8_UNORM, 1);
    let direct = texture(&mut memory, DXGI_FORMAT_R8G8B8A8_UINT, 0);
    let staged = texture(&mut memory, DXGI_FORMAT_R32_UINT, 0);
    let views = [direct.0, staged.0];
    let list = host.new_list().unwrap();
    for view in views {
        assert_eq!(alias_of(view), Some(source.0));
    }
    let src = host_copy(source.0).unwrap();
    let before = crate::texture::alias_counts();
    let first = fill(host, &list, source.0, D3D12_RESOURCE_STATE_COMMON, 9);
    for view in views {
        assert!(crate::texture::alias(&list, view, source.0));
        assert!(crate::texture::alias(&list, view, source.0));
    }
    let after_first = crate::texture::alias_counts();
    let expected = fill(host, &list, source.0, D3D12_RESOURCE_STATE_GENERIC_READ, 131);
    // This SRV read hid the previous write when only the last use was checked.
    list.uses(source.0, &src, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0 as u32);
    for view in views.into_iter().rev() {
        assert!(crate::texture::alias(&list, view, source.0));
        assert!(crate::texture::alias(&list, view, source.0));
        let to = host_copy(view).unwrap();
        // SAFETY: always written by the first alias call and kept until list reset.
        unsafe {
            list.list.ResourceBarrier(&[transition(&to.texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        }
    }
    let after_second = crate::texture::alias_counts();
    list.close();
    host.execute(&[&list]);
    let mut matches = [false; 2];
    for (index, view) in views.iter().enumerate() {
        let copy = host_copy(*view).unwrap();
        let (fp, bytes) = footprint_for(host, &copy.texture);
        let got = host.read_now(&copy.texture, &[(0, fp)], bytes, HEIGHT, WIDTH * 4).unwrap();
        matches[index] = got.as_ref() == expected;
        println!("view {index}, {} bytes, stale={}, fresh={}", got.len(), got.as_ref() == first, matches[index]);
    }
    list.release();
    // SAFETY: a query on the live offline device.
    unsafe { host.device.GetDeviceRemovedReason().unwrap() };
    println!("alias counters {before:?} -> {after_first:?} -> {after_second:?}");
    assert_eq!(matches, [true; 2]);
    let copies = if crate::texture::alias_direct_enabled() { [1, 1] } else { [0, 2] };
    for i in 0..2 {
        assert_eq!(after_first[i] - before[i], copies[i]);
        assert_eq!(after_second[i] - after_first[i], copies[i]);
    }
}

#[test]
#[ignore = "requires an isolated D3D12 device and synthetic format changes"]
fn replacing_an_alias_source_rechecks_copy_compatibility() {
    let _guard = crate::queue::QUEUE_TEST.lock().unwrap_or_else(|e| e.into_inner());
    let host = offline_host().expect("D3D12 device");
    println!("D3D12 adapter: {}", adapter_name(host));
    let mut memory = vec![0u8; 1 << 16];
    let view = texture(&mut memory, DXGI_FORMAT_R8G8B8A8_UINT, 0);
    let dest = host_copy(view.0).unwrap();
    let list = host.new_list().unwrap();
    let start = crate::texture::alias_counts();
    let mut expected = Vec::new();
    let mut sources = Vec::new();
    for (i, format) in [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R8G8B8A8_UNORM].into_iter().enumerate() {
        let src = texture(&mut memory, format, 1);
        assert_eq!(alias_of(view.0), Some(src.0));
        expected = fill(host, &list, src.0, D3D12_RESOURCE_STATE_COMMON, (i * 63) as u8);
        // Source generations are equal. Only their identity differs.
        assert!(crate::texture::alias(&list, view.0, src.0));
        assert!(crate::texture::alias(&list, view.0, src.0));
        sources.push(src);
    }
    let end = crate::texture::alias_counts();
    let counts = [end[0] - start[0], end[1] - start[1]];
    assert_eq!(counts, if crate::texture::alias_direct_enabled() { [2, 1] } else { [0, 3] });
    // SAFETY: the alias was promoted to COPY_DEST in this list and is kept live.
    unsafe {
        list.list.ResourceBarrier(&[transition(&dest.texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
    }
    list.close();
    host.execute(&[&list]);
    let (fp, bytes) = footprint_for(host, &dest.texture);
    let got = host.read_now(&dest.texture, &[(0, fp)], bytes, HEIGHT, WIDTH * 4).unwrap();
    assert!(got.as_ref() == expected);
    list.release();
    // SAFETY: query the live device after the final readback.
    unsafe { host.device.GetDeviceRemovedReason().unwrap() };
}
