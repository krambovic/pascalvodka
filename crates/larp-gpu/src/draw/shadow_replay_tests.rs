//! Graphics replay is lazy. Exercise the early mesh guards without a device,
//! environment changes or a live title resource.

use super::{D3D12_VIEWPORT, MeshShadow, State};
use crate::descriptor;
use std::ptr::null;

const FAR: Option<u32> = Some(2);
const ATLAS: (u32, u32) = (768, 3072);

fn viewport(row: u32) -> D3D12_VIEWPORT {
    D3D12_VIEWPORT { TopLeftY: (row * 768) as f32, Width: 768.0, Height: 768.0, ..Default::default() }
}

// Only the captured view records survive. The mock resolver supplies live
// textures in the order targets_viewed would query them, never by handle.
fn fixture() -> (Box<State>, descriptor::RtvRecord) {
    let mut state = Box::<State>::default();
    state.clear();
    let mut slot = [0u64; 16];
    let handle = slot.as_mut_ptr() as u64;
    descriptor::create_dsv(null(), null(), null(), handle);
    state.depth_view = descriptor::dsv_record(handle);
    state.targets_set = true;
    descriptor::create_rtv(null(), null(), null(), handle);
    (state, descriptor::rtv_record(handle).unwrap())
}

fn resolve(state: &mut State, resources: &[Option<(u32, u32)>]) -> bool {
    let mut hosts = resources.iter().copied();
    let skip = state.shadow_skip_with(|_| hosts.next().expect("unexpected texture lookup"), |size| size);
    assert_eq!(hosts.len(), 0);
    skip
}

#[test]
fn first_mesh_before_replay_sees_the_far_cascade_in_either_order() {
    for viewport_first in [false, true] {
        let (mut state, _) = fixture();
        state.targets.push(42); // old host binding, not a current colour target
        if viewport_first {
            state.note_viewports(&[viewport(2)], FAR);
        }
        state.defer_shadow_targets(FAR);
        if !viewport_first {
            state.note_viewports(&[viewport(2)], FAR);
        }
        assert!(matches!(state.mesh_shadow, MeshShadow::Pending(2)));
        assert!(resolve(&mut state, &[Some(ATLAS)]));
        assert!(state.pending_replay);
        assert!(state.skip_shadow_mesh()); // compact run declines
        assert!(state.far_shadow_mesh()); // direct and scalar indirect fallback
        assert!(resolve(&mut state, &[])); // no more resource queries

        state.note_viewports(&[viewport(1)], FAR);
        assert!(!state.skip_shadow_mesh());
        assert!(!state.far_shadow_mesh());
        state.note_viewports(&[viewport(3)], FAR);
        assert!(resolve(&mut state, &[]));
    }
}

#[test]
fn changing_from_an_atlas_to_colour_or_a_lamp_clears_the_cached_skip() {
    for foreign in [false, true] {
        let (mut state, colour) = fixture();
        state.note_viewports(&[viewport(2)], FAR);
        state.depth_only_size = ATLAS;
        state.cache_mesh_shadow(FAR);
        assert!(state.skip_shadow_mesh());

        state.mark_replay_needed(foreign);
        state.target_views.push(colour);
        state.defer_shadow_targets(FAR);
        assert!(!resolve(&mut state, &[Some(ATLAS)])); // live RTV; no DSV lookup
        assert_eq!(state.depth_only_size, (0, 0));
        assert!(!state.far_shadow_mesh());
        assert!(state.pending_replay);

        state.defer_shadow_targets(FAR);
        assert!(resolve(&mut state, &[None, Some(ATLAS)])); // null RTV
        state.target_views.clear();
        state.defer_shadow_targets(FAR);
        assert!(!resolve(&mut state, &[Some((768, 768))]));
        assert!(!state.skip_shadow_mesh());
    }
}

#[test]
fn disabled_missing_or_reset_targets_do_not_carry_a_pending_decision() {
    let (mut state, _) = fixture();
    state.note_viewports(&[viewport(3)], FAR);
    state.defer_shadow_targets(FAR);
    assert!(!resolve(&mut state, &[None])); // no host depth copy
    state.defer_shadow_targets(None);
    assert!(!resolve(&mut state, &[]));
    state.defer_shadow_targets(FAR);
    state.depth_view = None;
    state.defer_shadow_targets(FAR);
    assert!(!resolve(&mut state, &[]));

    let (mut state, _) = fixture();
    state.defer_shadow_targets(FAR);
    state.clear();
    assert!(!resolve(&mut state, &[]));
}
