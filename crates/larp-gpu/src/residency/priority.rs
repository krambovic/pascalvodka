//! Optional WDDM priority hints for new allocations, separate from async paging.
//! Adapted from MarceloPNogueira, nogueiraaaabb/aura e0a28e2 (GPL-3.0-or-later).
//! Only committed resources and owning heaps are eligible. The alias pool retains
//! its independent LARP_RESIDENCY_ALIAS_POOL policy. No MakeResident or fence work.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock};

use windows::Win32::Foundation::{E_NOINTERFACE, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::hostmem::{Place, place_of};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Tier {
    Critical,
    Elevated,
    Low,
}

impl Tier {
    fn raw(self) -> D3D12_RESIDENCY_PRIORITY {
        match self {
            Self::Critical => D3D12_RESIDENCY_PRIORITY_HIGH,
            // AURA's intermediate hint: above NORMAL, below HIGH (unsigned order).
            Self::Elevated => D3D12_RESIDENCY_PRIORITY(0x9000_0000u32 as i32),
            Self::Low => D3D12_RESIDENCY_PRIORITY_LOW,
        }
    }

    fn texture(flags: D3D12_RESOURCE_FLAGS) -> Option<Self> {
        if flags.contains(D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)
            || flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)
        {
            Some(Self::Critical)
        } else if flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) {
            Some(Self::Elevated)
        } else {
            // In particular, never tag the read-only textures on the paging queue.
            None
        }
    }

    fn buffer(properties: &D3D12_HEAP_PROPERTIES) -> Self {
        match place_of(properties) {
            Place::Card => Self::Elevated,
            Place::Pc => Self::Low,
        }
    }
}

fn requested(value: Option<&str>) -> bool {
    value.map(str::trim) == Some("1")
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = requested(std::env::var("LARP_RESIDENCY_PRIORITY").ok().as_deref());
        if on {
            tracing::info!("residency: tiered WDDM hints (LARP_RESIDENCY_PRIORITY=1)");
        }
        on
    })
}

// Successes by tier, then failures. Do not mix in background heap growth.
#[cfg(test)]
thread_local! {
    static HINTS: std::cell::Cell<[usize; 4]> = const { std::cell::Cell::new([0; 4]) };
}

fn apply(device: &ID3D12Device, object: &impl Interface, tier: Tier) {
    // One device per process. An unsupported hint must never fail an allocation.
    static UNSUPPORTED: AtomicBool = AtomicBool::new(false);
    if !enabled() || UNSUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    let set = || -> windows::core::Result<()> {
        let device = device.cast::<ID3D12Device1>()?;
        let objects = [Some(object.cast::<ID3D12Pageable>()?)];
        let priorities = [tier.raw()];
        // SAFETY: one live pageable from this device and one matching hint.
        unsafe { device.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) }
    };
    let result = set();
    #[cfg(test)]
    {
        let mut counts = HINTS.get();
        counts[if result.is_ok() { tier as usize } else { 3 }] += 1;
        HINTS.set(counts);
    }
    if let Err(error) = result {
        if error.code() == E_NOINTERFACE || error.code() == E_NOTIMPL {
            if !UNSUPPORTED.swap(true, Ordering::Relaxed) {
                tracing::info!(%error, "residency: priority hints unsupported");
            }
        } else {
            static SAID: Once = Once::new();
            SAID.call_once(|| tracing::warn!(%error, ?tier, "residency: priority refused (once)"));
        }
    }
}

pub(crate) fn committed_texture(
    device: &ID3D12Device,
    texture: &ID3D12Resource,
    flags: D3D12_RESOURCE_FLAGS,
) {
    if let Some(tier) = Tier::texture(flags) {
        apply(device, texture, tier);
    }
}

/// Committed depth twins and frame-generation/sharpening scratch surfaces.
pub(crate) fn frame_resource(device: &ID3D12Device, resource: &ID3D12Resource) {
    apply(device, resource, Tier::Critical);
}

pub(crate) fn committed_buffer(
    device: &ID3D12Device,
    buffer: &ID3D12Resource,
    properties: &D3D12_HEAP_PROPERTIES,
) {
    apply(device, buffer, Tier::buffer(properties));
}

/// The entire heap, once, before publishing it for suballocation.
pub(crate) fn pooled_heap(device: &ID3D12Device, heap: &ID3D12Heap, on_card: bool) {
    apply(device, heap, if on_card { Tier::Critical } else { Tier::Low });
}

/// A dedicated card-local heap, not the placed buffers that alias its bytes.
pub(crate) fn work_heap(device: &ID3D12Device, heap: &ID3D12Heap) {
    apply(device, heap, Tier::Elevated);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorities_require_explicit_opt_in_and_stay_below_maximum() {
        assert!(!requested(None));
        for value in ["", "0", "off", "true", "01", " 2 "] {
            assert!(!requested(Some(value)));
        }
        assert!(requested(Some(" 1\r\n")));
        let normal = D3D12_RESIDENCY_PRIORITY_NORMAL.0 as u32;
        let elevated = Tier::Elevated.raw().0 as u32;
        let high = Tier::Critical.raw().0 as u32;
        assert!((Tier::Low.raw().0 as u32) < normal);
        assert!(normal < elevated && elevated < high);
        assert_eq!(high, D3D12_RESIDENCY_PRIORITY_HIGH.0 as u32);
        assert!(high < D3D12_RESIDENCY_PRIORITY_MAXIMUM.0 as u32);
    }

    #[test]
    fn read_only_textures_are_untouched_and_targets_outrank_uavs() {
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        assert_eq!(Tier::texture(D3D12_RESOURCE_FLAG_NONE), None);
        assert_eq!(Tier::texture(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE), None);
        assert_eq!(Tier::texture(uav), Some(Tier::Elevated));
        for target in [
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
        ] {
            assert_eq!(Tier::texture(target), Some(Tier::Critical));
            assert_eq!(Tier::texture(target | uav), Some(Tier::Critical));
        }
    }

    #[test]
    fn buffer_tier_follows_physical_memory_not_cpu_visibility() {
        let tier = |ty, pool| Tier::buffer(&D3D12_HEAP_PROPERTIES {
            Type: ty,
            MemoryPoolPreference: pool,
            ..Default::default()
        });
        for ty in [D3D12_HEAP_TYPE_UPLOAD, D3D12_HEAP_TYPE_READBACK] {
            assert_eq!(tier(ty, D3D12_MEMORY_POOL_UNKNOWN), Tier::Low);
        }
        for ty in [D3D12_HEAP_TYPE_DEFAULT, D3D12_HEAP_TYPE_GPU_UPLOAD] {
            assert_eq!(tier(ty, D3D12_MEMORY_POOL_UNKNOWN), Tier::Elevated);
        }
        assert_eq!(tier(D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0), Tier::Low);
        assert_eq!(tier(D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L1), Tier::Elevated);
    }

    #[test]
    #[ignore = "requires D3D12; run separately with LARP_RESIDENCY_PRIORITY=0 and 1"]
    fn only_owning_allocations_get_priority_hints() {
        use crate::hostmem::Pool;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

        let host = crate::host::offline_host().unwrap();
        println!("D3D12 adapter: {}", crate::host::wait_test_support::adapter_name(host));
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        HINTS.set([0; 4]);
        let _frame = crate::dlssfg::texture(&desc, D3D12_RESOURCE_STATE_COMMON).unwrap();
        let _uav = host.uav_buffer(Pool::Bind, 65536).unwrap();
        let (shared, _) = host.shared_buffer(Pool::Upload, 65536).unwrap();
        // SAFETY: shared_buffer mapped subresource zero; this test never writes to it.
        unsafe { shared.Unmap(0, Some(&D3D12_RANGE::default())) };
        let (placed, heap) = host.uav_buffer_in_heap(Pool::Bind, 65536).unwrap();
        let before_alias = HINTS.get();
        let alias = host.uav_buffer_from(&heap, 0, 65536).unwrap();
        drop((alias, placed));
        assert_eq!(HINTS.get(), before_alias, "placed buffer must not retag the heap");
        println!("tiered={} [critical, elevated, low, failed]={before_alias:?}", enabled());
        assert_eq!(before_alias, if enabled() { [1, 2, 1, 0] } else { [0; 4] });
        // SAFETY: the offline device remains alive for this whole test.
        unsafe { host.device.GetDeviceRemovedReason() }.unwrap();
    }
}
