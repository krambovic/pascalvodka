//! Root upload views reached through direct and indirect State::bind calls.

use super::{State, root_srv_at, view_bias};

#[test]
fn first_hit_matches_the_original_two_scans_across_block_changes() {
    let mut state = Box::<State>::default();
    let mut original = Vec::new();
    let ranges = [(0x2_0100, 0), (0x2_0100, 32), (0x2_0000, 0x110), (0x2_0120, 9), (u64::MAX - 15, 16)];
    for (start, len) in ranges {
        state.upload_block(start, len);
        if len != 0 {
            original.push((start, len));
        }
        let addresses = (0x1_ffff..=0x2_0129).chain(u64::MAX - 16..=u64::MAX).chain([0]);
        for addr in addresses {
            let hit = original.iter().any(|&(s, n)| s <= addr && addr - s < n);
            let expected = hit.then(|| *original.iter().find(|&&(s, n)| s <= addr && addr - s < n).unwrap());
            assert_eq!(state.upload_block_at(addr).map(|b| (b.start, b.len)), expected);
            state.set_view(false, 0, addr, 0);
            let bias = view_bias(&state.graphics, &state.upload_blocks, 0, |_| Some(99));
            assert_eq!(bias, if hit { (addr & 15) as u32 } else { 99 });
        }
    }
    state.clear();
    assert!(state.upload_block_at(0x2_0100).is_none());
}

#[test]
#[ignore = "requires an isolated offline D3D12 device and synchronous readback"]
fn late_writes_reach_graphics_and_compute_upload_views_across_a_cut() {
    use crate::host::{offline_host, root_param_descriptor, root_signature_from_params};
    use crate::hostmem::Pool;
    use windows::Win32::Graphics::Direct3D12::{D3D12_RANGE, D3D12_ROOT_PARAMETER_TYPE_SRV};

    const BLOCK: usize = 512;
    const SIZE: usize = 33 * BLOCK;
    const PICKS: [(usize, usize); 6] = [(32, 257), (0, 0), (16, 29), (32, 256), (32, 511), (0, 15)];
    const BYTES: usize = 16 * PICKS.len();
    #[repr(C, align(16))]
    struct Input([u8; SIZE]);
    let mut input = Box::new(Input([0; SIZE]));
    let ptr = input.0.as_mut_ptr();
    let host = offline_host().unwrap();
    let root = root_signature_from_params(&host.device, &[root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0)]).unwrap();
    let mut state = Box::<State>::default();
    for at in (0..SIZE).step_by(BLOCK) {
        state.upload_block(ptr as u64 + at as u64, BLOCK as u64);
    }
    for (pass, compute) in [false, true].into_iter().enumerate() {
        let list = host.new_list().unwrap();
        let back = host.read_back_buffer(Pool::ReadBack, BYTES as u64).unwrap();
        if pass != 0 {
            state.replay(&list);
            assert!(state.upload_blocks.iter().all(|b| b.copy.is_none()));
        }
        // SAFETY: parameter zero is an SRV at both bind points.
        unsafe {
            if compute {
                list.list.SetComputeRootSignature(&root);
            } else {
                list.list.SetGraphicsRootSignature(&root);
            }
        }
        state.sent.begin(compute);
        let value = |at: usize| (1 + pass * 53 + (at / BLOCK) * 31 + (at % BLOCK) * 7) as u8;
        let mut expected = [0u8; BYTES];
        for (i, (index, into)) in PICKS.into_iter().enumerate() {
            let address = ptr as u64 + (index * BLOCK + into) as u64;
            state.set_view(compute, 0, address, 0);
            let bias = view_bias(state.roots_ref(compute), &state.upload_blocks, 0, |_| panic!("unexpected shadow"));
            let gpu = state.root_srv(&list, address, 0, true).unwrap();
            assert!(root_srv_at(&mut state.sent, &list, Some(gpu), 0, compute));
            let (buffer, offset, base) = state.upload_blocks[index].copy.as_ref().unwrap();
            let sent = state.sent.had[usize::from(compute)][0].value;
            assert_eq!(sent + u64::from(bias), *base + into as u64);
            assert_eq!(sent - *base, (into & !15) as u64);
            // Copy the exact 16-byte region named by the root, not a shader result.
            // SAFETY: the aligned region fits the block, including its last byte.
            unsafe { list.list.CopyBufferRegion(&back, (i * 16) as u64, buffer, *offset + (sent - *base), 16) };
            for j in 0..16 {
                expected[i * 16 + j] = value(index * BLOCK + (into & !15) + j);
            }
        }
        assert_eq!(state.upload_blocks.iter().filter(|b| b.copy.is_some()).count(), 3);
        // Change every byte *after* binding. FillUpload must sample the new data.
        for at in 0..SIZE {
            // SAFETY: the input allocation remains live, and neither list is in flight.
            unsafe { ptr.add(at).write(value(at)) };
        }
        list.note_gpu_work();
        list.close();
        host.execute(&[&list]);
        // SAFETY: all six copies completed and populated the entire readback.
        let result = unsafe {
            host.device.GetDeviceRemovedReason().unwrap();
            let mut mapped = std::ptr::null_mut();
            back.Map(0, None, Some(&mut mapped)).unwrap();
            let bytes = mapped.cast::<[u8; BYTES]>().read_unaligned();
            back.Unmap(0, Some(&D3D12_RANGE::default()));
            bytes
        };
        assert_eq!(result, expected, "pass {pass}");
        list.release();
    }
    state.clear();
}
