//! Synthetic AMER wind-volume test. Never installed as a replacement.
//! Source, limitations and commands: README.md beside this file.
//! SPDX-License-Identifier: GPL-3.0-or-later

use super::super::{Container, DxilProgram, FourCC, HostShader, HwStage, RootType, UserData};
use super::{Pool, SLOT_SHIFTS, SLOT_TABLES, pipeline, transition};
use std::fs;
use std::path::PathBuf;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const HASH: &str = "cc7b23cc0b6a8eba";
const SOURCE: &str = include_str!("cc7b23cc0b6a8eba.compute.hlsl");
const LAYOUT: &str = include_str!("../../../../../shaders/replace/view_heap_layout.hlsli");
const SIDE: usize = 8;
const TEXELS: usize = SIDE * SIDE * SIDE;
const PITCH: usize = 256; // bytes; only the first 128 bytes in each row are texels
const BYTES: usize = SIDE * SIDE * PITCH;
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
const SENTINEL: [u32; 4] = [0, 0.25f32.to_bits(), (-0.25f32).to_bits(), 0];
const T1: usize = 4096; // list begins 512 bytes into t252, multiplied by eight for b0

// Explicitly synthetic slots. HostShader::user_data_dwords rounds up to four.
// The real native user-data layout is not encoded by the replacement PSV.
fn fixture_host() -> HostShader {
    HostShader {
        stage: HwStage::Cs,
        dxil: vec![],
        user_data: vec![
            UserData { index: 4, slot: 0, root: RootType::Table, dword: 0 },
            UserData { index: 5, slot: 1, root: RootType::Table, dword: 0 },
            UserData { index: 6, slot: 2, root: RootType::Constants, dword: 0 },
        ],
        samplers: vec![],
        static_samplers: vec![],
        root_cbvs: vec![],
        root_srvs: vec![SLOT_TABLES, SLOT_SHIFTS],
        root_uavs: vec![],
        root_indexed_views: vec![],
        half_views: vec![],
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: vec![],
        slot_views: vec![],
    }
}

// A sanity check on this fixture, not a way to identify this shader by layout.
// In particular an eight-dword b0 with a host-only value at index 6 is NOT
// sufficient. PSV alone could not distinguish that from the volume count.
fn wind_layout(host: &HostShader) -> bool {
    if host.stage != HwStage::Cs || host.user_data_dwords() != 8 {
        return false;
    }
    let one = |index| {
        let mut words = host.user_data.iter().filter(|u| u.index == index);
        let first = words.next()?;
        words.next().is_none().then_some(first)
    };
    let (Some(a), Some(b), Some(c)) = (one(4), one(5), one(6)) else {
        return false;
    };
    a.root == RootType::Table
        && b.root == RootType::Table
        && c.root == RootType::Constants
        && a.dword == 0
        && b.dword == 0
        && a.slot != b.slot
        && a.slot != c.slot
        && b.slot != c.slot
        && host.root_srvs.contains(&SLOT_TABLES)
        && host.root_srvs.contains(&SLOT_SHIFTS)
}

#[test]
fn rejects_aliases_even_with_eight_dwords() {
    let mut host = fixture_host();
    assert!(wind_layout(&host));
    host.user_data[2].root = RootType::Other(larp_shader::emit::USER_GROUP_BASE);
    assert_eq!(host.user_data_dwords(), 8);
    assert!(!wind_layout(&host));
    let mut host = fixture_host();
    host.user_data[1].slot = 0;
    assert!(!wind_layout(&host));
    let mut host = fixture_host();
    let _ = host.user_data.pop();
    assert_eq!(host.user_data_dwords(), 8);
    assert!(!wind_layout(&host));
    let mut host = fixture_host();
    let _ = host.root_srvs.pop();
    assert!(!wind_layout(&host));
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        for name in ["wind.hlsl", "view_heap_layout.hlsli", "wind.dxil", "wind.ll"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

// Only run locally built code from the two reviewed sources compiled into
// this test. Never load a supplied DXIL path or register the fixture globally.
fn compile(host: &HostShader) -> Vec<u8> {
    use std::time::{SystemTime, UNIX_EPOCH};

    let dxc = PathBuf::from(std::env::var_os("DXC").expect("set DXC to the trusted dxc.exe"));
    assert!(dxc.is_absolute() && dxc.is_file(), "DXC must be an absolute path");
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("wind-{nonce}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let scratch = Scratch(dir);
    let at = &scratch.0;
    fs::write(at.join("wind.hlsl"), SOURCE).unwrap();
    fs::write(at.join("view_heap_layout.hlsli"), LAYOUT).unwrap();
    let result = std::process::Command::new(dxc)
        .current_dir(at)
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
        .args(["wind.hlsl", "-Fo", "wind.dxil", "-Fc", "wind.ll"])
        .output()
        .unwrap();
    assert!(result.status.success(), "DXC: {}", String::from_utf8_lossy(&result.stderr));
    let (bytes, repaired, bindings) =
        super::super::container(&at.join("wind.dxil"), "compute", larp_shader::ShaderKind::Compute)
            .expect("validated DXBC container with no custom root");
    assert!(!repaired, "expected a valid DXC container digest");
    let c = Container::parse(&bytes).unwrap();
    let program = DxilProgram::parse(c.part(FourCC::DXIL).unwrap().data).unwrap();
    assert_eq!(program.shader_model, (6, 6));
    let psv = c.part(FourCC::PSV0).unwrap().data;
    let word = |offset: usize| u32::from_le_bytes(psv[offset..offset + 4].try_into().unwrap());
    assert!(word(0) >= 48, "PSV runtime info v2 or later required");
    assert_eq!(psv[4 + 24], 5, "compute stage");
    assert_eq!([word(40), word(44), word(48)], [4; 3], "numthreads");
    let mut slots = Vec::new();
    for b in &bindings {
        assert_eq!(b.lower, b.upper);
        assert!(!b.structure);
        assert!(super::super::declared(host, b, b.lower), "{b}");
        slots.push((b.kind, b.space, b.lower));
    }
    slots.sort_unstable();
    assert_eq!(slots, [(2, 0, 0), (4, 1, 252), (4, 1, 253)]);
    assert!(wind_layout(host));
    // PSV records CBV b0 but not its size. Check the DXC listing separately.
    let listing = fs::read_to_string(at.join("wind.ll")).unwrap();
    let comments: String = listing
        .lines()
        .filter(|s| s.starts_with(';'))
        .flat_map(str::split_whitespace)
        .collect();
    check_b0(&comments);
    let digest = u128::from_be_bytes(c.digest);
    eprintln!("{HASH}: DXBC {digest:032x}, cs_6_6 [4,4,4], b0=32 B, t252/t253 space1");
    bytes
}

fn check_b0(comments: &str) {
    // -Fc on stripped DXIL can either keep the original layout annotations
    // or print a byte array. There is only one cbuffer (checked in PSV0).
    let annotated = comments.contains("uint4ud0;;Offset:0")
        && comments.contains("uint4ud1;;Offset:16")
        && comments.contains("}cb0;;Offset:0Size:32");
    let stripped = comments.contains("[32xi8](typeannotationnotpresent)");
    assert!(annotated || stripped, "expected exactly 32 bytes of user data");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Empty,
    Sphere,
    Hemisphere,
}

const CASES: [(Case, usize); 3] = [(Case::Empty, 0), (Case::Sphere, 4), (Case::Hemisphere, 2)];

// Independent closed-form oracle, not the shader's geometry implementation.
// The only possible hit row is y=z=0. Velocity magnitude 4 exceeds the
// clamp (1), so the answer is exact, regardless of reciprocal approximation.
fn expected(case: Case, x: usize, y: usize, z: usize) -> [u32; 4] {
    if y != 0 || z != 0 || x >= 4 || case == Case::Empty || (case == Case::Hemisphere && x < 2) {
        return SENTINEL;
    }
    let sign = if x < 2 { -1.0f32 } else { 1.0 };
    [sign.to_bits(), SENTINEL[1], SENTINEL[2], 1.0f32.to_bits()]
}

#[test]
fn oracle_counts() {
    for (case, expected_changes) in CASES {
        let changes = (0..TEXELS)
            .filter(|&i| expected(case, i % SIDE, i / SIDE % SIDE, i / SIDE / SIDE) != SENTINEL)
            .count();
        assert_eq!(changes, expected_changes);
    }
}

#[test]
#[ignore = "requires DXC at an absolute path, no GPU"]
fn compiled_contract() {
    let _ = compile(&fixture_host());
}

#[test]
#[ignore = "requires DXC at an absolute path, Agility SDK and a GTX 1070"]
fn wind_readback() {
    let interface = fixture_host();
    let dxil = compile(&interface);
    let host = crate::host::offline_host().expect("offline D3D12 device");
    assert!(host.pascal_1070());
    let device = &host.device;
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: FORMAT, ..Default::default() };
    // SAFETY: the query buffer has exactly the type and size requested.
    unsafe {
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_FORMAT_SUPPORT,
                (&raw mut support).cast(),
                size_of_val(&support) as u32,
            )
            .unwrap();
    }
    assert!(support.Support1.contains(D3D12_FORMAT_SUPPORT1_TEXTURE3D));
    assert!(support.Support2.contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_LOAD));
    assert!(support.Support2.contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE));
    // The existing synthetic root has a spare, unused static sampler at s0.
    let (root, pso) = pipeline(device, HASH, interface.user_data_dwords(), 0, &dxil);
    let upload = |words: &[u32]| {
        let bytes = std::mem::size_of_val(words);
        let (buf, ptr) = host.upload_buffer(Pool::Upload, bytes as u64).unwrap();
        // SAFETY: upload storage covers the slice, not yet in GPU use.
        unsafe { std::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), ptr, bytes) };
        buf
    };
    // t252[0]: time constants (unused for type 4). t252[T1/32 + 0,1,2]:
    // grid, volume array, output. Never use high-bit in-heap descriptors.
    let mut slots = [1u32; 256];
    slots[T1 / 32..T1 / 32 + 3].copy_from_slice(&[2, 3, 4]);
    let table = upload(&slots);
    let zero = upload(&[0; 64]);
    let mut initial = [0u32; BYTES / 4];
    for row in initial.chunks_exact_mut(PITCH / 4) {
        for pixel in row[..4 * SIDE].chunks_exact_mut(4) {
            pixel.copy_from_slice(&SENTINEL);
        }
    }
    let seed = upload(&initial);
    let back = host.read_back_buffer(Pool::ReadBack, BYTES as u64).unwrap();
    const DST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
    const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    const SRC: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
        Width: SIDE as u64,
        Height: SIDE as u32,
        DepthOrArraySize: SIDE as u16,
        MipLevels: 1,
        Format: FORMAT,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let output = crate::dlssfg::texture(&desc, DST).unwrap();
    let tex = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: ManuallyDrop borrows the live output, as in check_directional.
        pResource: unsafe { std::mem::transmute_copy(&output) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    let buf = |res: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: seed and back outlive all copies.
        pResource: unsafe { std::mem::transmute_copy(res) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: FORMAT,
                    Width: SIDE as u32,
                    Height: SIDE as u32,
                    Depth: SIDE as u32,
                    RowPitch: PITCH as u32,
                },
            },
        },
    };

    for (case, expected_changes) in CASES {
        let hemi = case == Case::Hemisphere;
        // The last case also exercises t253 corrections for dword-aligned
        // raw views. Biases in the shift buffer are bytes, not dwords.
        let mut shifts = [0u32; 64];
        if hemi {
            shifts[2] = 4;
            shifts[3] = 12;
        }
        let bias = upload(&shifts);
        let mut grid = [0u32; 64];
        let g = shifts[2] as usize;
        grid[(g + 168) / 4] = 1.0f32.to_bits(); // voxel size, origin (0,0,0)
        grid[(g + 196) / 4] = 1.0f32.to_bits(); // maximum speed
        let grid = upload(&grid);
        let mut volume = [0u32; 208]; // one 796-byte record plus bias and padding
        let v = shifts[3] as usize;
        for (off, value) in [
            (0, 1.0f32), (16, 1.0), (32, 1.0), // identity linear transform
            (60, 4.0), (64, 1.0), (68, 1.0), // AABB min zero
            (84, if hemi { 1.0 } else { -1.0 }),
            (104, 2.0), (120, 0.5), (136, 0.5), // center
            (108, 1.0), // +X half-space
            (140, 2.0), (148, 4.0), // radius and strength
        ] {
            volume[(v + off) / 4] = value.to_bits();
        }
        volume[(v + 76) / 4] = 4; // radial, no node or time-scale reads
        let volume = upload(&volume);
        let heap: ID3D12DescriptorHeap;
        let batch = host.new_list().unwrap();
        let list = &batch.list;
        let b0 = [0u32, 0, 0, 0, 0, T1 as u32, u32::from(case != Case::Empty), 0];
        // SAFETY: all five heap indices and the raw byte ranges are in bounds.
        // Set the heap before the directly indexed root. Every resource and
        // view lives through the synchronous submission, including the copies.
        unsafe {
            let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
            heap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: kind,
                    NumDescriptors: 5,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .unwrap();
            let stride = device.GetDescriptorHandleIncrementSize(kind) as usize;
            let cpu = |slot: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + slot * stride,
            };
            for (slot, res) in [(0, &table), (1, &zero), (2, &grid), (3, &volume)] {
                let raw = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            NumElements: (res.GetDesc().Width / 4) as u32,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(res, Some(&raw), cpu(slot));
            }
            device.CreateUnorderedAccessView(&output, None::<&ID3D12Resource>, None, cpu(4));
            list.CopyTextureRegion(&tex, 0, 0, 0, &buf(&seed), None);
            list.ResourceBarrier(&[transition(&output, DST, UAV)]);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetComputeRoot32BitConstants(0, b0.len() as u32, b0.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.SetComputeRootShaderResourceView(2, bias.GetGPUVirtualAddress());
            list.SetPipelineState(&pso);
            list.Dispatch(1, 1, 1);
            list.ResourceBarrier(&[transition(&output, UAV, SRC)]);
            list.CopyTextureRegion(&buf(&back), 0, 0, 0, &tex, None);
            list.ResourceBarrier(&[transition(&output, SRC, DST)]);
        }
        batch.note_gpu_work();
        batch.close();
        host.execute(&[&batch]);
        batch.release();
        let mut observed = [[0u32; 4]; TEXELS];
        // SAFETY: after completion only read the initialized 8 texels on
        // each row. Neither the row padding nor the last 128 bytes are data.
        unsafe {
            device.GetDeviceRemovedReason().expect("live GPU after wind dispatch");
            let mut ptr = std::ptr::null_mut();
            back.Map(0, None, Some(&mut ptr)).unwrap();
            for (i, row) in observed.chunks_exact_mut(SIDE).enumerate() {
                let src = ptr.cast::<u8>().add(i * PITCH).cast::<[u32; 4]>();
                std::ptr::copy_nonoverlapping(src, row.as_mut_ptr(), SIDE);
            }
            back.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        let mut changed = 0;
        for (i, got) in observed.into_iter().enumerate() {
            let (x, y, z) = (i % SIDE, i / SIDE % SIDE, i / SIDE / SIDE);
            assert_eq!(got, expected(case, x, y, z), "{HASH} {case:?} ({x},{y},{z})");
            changed += usize::from(got != SENTINEL);
        }
        assert_eq!(changed, expected_changes);
        eprintln!("{HASH} {case:?}: {changed}/{TEXELS} changed, {} guards", TEXELS - changed);
    }
}
