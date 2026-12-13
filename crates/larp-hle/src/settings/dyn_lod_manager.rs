//! Exercise the live settings path with a private manager and a synthetic clock.

use super::*;
use std::time::{Duration, Instant};

static PENDING: Mutex<Option<[u8; BLOCK_SIZE]>> = Mutex::new(None);

extern "system" fn record(_manager: usize, block: usize) -> u8 {
    // SAFETY: asking_at passes the full copy; never retain its pointer.
    let copy = unsafe { *(block as *const [u8; BLOCK_SIZE]) };
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(copy);
    1
}

#[test]
fn dynamic_lod_only_updates_the_unpinned_field_through_the_live_manager() {
    // The global settings, menu and callback are private to the child.
    const CHILD: &str = "LARP_TEST_DYNAMIC_LOD_MANAGER";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, "1")
            .env("LARP_DYN_LOD", "15,19,0.5,1.0")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed;"),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let table = larp_game::hooks::hooks(
        "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    )
    .unwrap()
    .settings
    .as_ref()
    .unwrap();
    let option = |key: &str, choice: &str| {
        let def = SETTINGS.iter().find(|def| def.key == key).unwrap();
        let pick = parse(def, choice).unwrap();
        Opt { def, wanted: pick, running: pick, queued: None, title: None, env: None }
    };
    let opts = vec![
        option("lod_scale", "default"),
        option("draw_scale", "90%"),
        option("grass_lod", "default"),
        option("small_cull_threshold", "default"),
    ];
    let lod = opts[0].def.target;
    let mut initial = [0; BLOCK_SIZE];
    // SAFETY: fields are from the table; the array is the full block size.
    unsafe {
        put(initial.as_mut_ptr(), lod, 1.0);
        put(initial.as_mut_ptr(), opts[2].def.target, 1.0);
        put(initial.as_mut_ptr(), opts[3].def.target, 0.25);
        write(initial.as_mut_ptr(), 0x230, Kind::U32, 1.0);
    }
    let saved = "[untested]\nlod_scale = default\n";
    *state() = Some(State {
        path: PathBuf::new(),
        file: file::File::parse(saved),
        opts,
        menu: menu::Menu::default(),
        manager: None,
        live: false,
        applied: false,
        dynamic_lod: None,
    });

    // The manager and the one method the hook calls stay alive through all frames.
    let word = std::mem::size_of::<usize>();
    assert_eq!(table.set_slot % word, 0);
    let mut vtable = vec![0usize; table.set_slot / word + 1];
    vtable[table.set_slot / word] = record as *const () as usize;
    let bytes = (table.current_at + BLOCK_SIZE)
        .max(table.pending_flag_at + 1)
        .max(table.restart_flag_at + 1);
    let mut storage = vec![0usize; bytes.div_ceil(word)];
    storage[0] = vtable.as_ptr() as usize;
    let manager = storage.as_mut_ptr() as usize;
    let current = (manager + table.current_at) as *mut [u8; BLOCK_SIZE];
    let commit = |mut block: [u8; BLOCK_SIZE]| {
        // SAFETY: own current block, same layout as the hook expects.
        unsafe {
            applying(block.as_mut_ptr());
            *current = block;
        }
        block
    };
    let mut now = Instant::now();
    let mut frame = 0;
    let mut frames = |n: usize| {
        let mut pending = None;
        for _ in 0..n {
            assert!(pending.is_none(), "unexpected early settings change");
            now += Duration::from_millis(100);
            frame += 1;
            // Deliberately over-poll the condition within each base frame.
            for offset in [0, 10, 20] {
                let stamp = now + Duration::from_millis(offset);
                // SAFETY: private manager with valid flags, current block and recording vtable.
                unsafe { asking_at(manager, || (frame, stamp)) };
            }
            pending = PENDING.lock().unwrap().take();
        }
        pending
    };
    hooked(table, false);
    assert!(!DYNAMIC_LOD.load(Ordering::Acquire));
    hooked(table, true);
    assert!(DYNAMIC_LOD.load(Ordering::Acquire));
    assert!(frames(21).is_none()); // Before the first apply.
    let mut expected = commit(initial);
    for flag in [table.pending_flag_at, table.restart_flag_at] {
        assert!(frames(20).is_none());
        // SAFETY: both bytes are in the private storage allocated above.
        unsafe { *((manager + flag) as *mut u8) = 1 };
        assert!(frames(1).is_none());
        unsafe { *((manager + flag) as *mut u8) = 0 };
    }
    assert!(frames(20).is_none());
    state().as_mut().unwrap().menu.open = true;
    assert!(frames(1).is_none());
    state().as_mut().unwrap().menu.open = false;

    // At 10 fps drop from the composite 90% cap. The entire remainder of
    // the block (including grass, culling and texture detail) is identical.
    let pending = frames(21).unwrap();
    // SAFETY: only the existing object LOD field in this full block.
    unsafe { put(expected.as_mut_ptr(), lod, f64::from(0.9f32 * 0.87)) };
    assert_eq!(pending, expected);
    assert_eq!(commit(pending), expected);
    assert_eq!(commit(expected), expected);
    assert_eq!(state().as_ref().unwrap().opts[0].title, Some(1.0));

    let queue = |index: usize, text: &str| {
        let mut guard = state();
        let opt = &mut guard.as_mut().unwrap().opts[index];
        opt.queued = Some(parse(opt.def, text).unwrap());
        QUEUED.store(true, Ordering::Release);
    };
    let object_lod = |b: &[u8; BLOCK_SIZE]| {
        // SAFETY: the same field and full block.
        unsafe { get(b.as_ptr(), lod).unwrap() as f32 }
    };
    queue(0, "0.75");
    assert_eq!(object_lod(&commit(frames(1).unwrap())), 0.75);
    assert!(frames(45).is_none());
    queue(0, "default");
    assert_eq!(object_lod(&commit(frames(1).unwrap())), 0.9);
    assert_eq!(object_lod(&commit(frames(21).unwrap())), 0.9 * 0.87);
    queue(1, "40%");
    assert_eq!(object_lod(&commit(frames(1).unwrap())), 0.4);
    assert!(frames(45).is_none()); // Do not increase a manually lowered cap.
    assert_eq!(state().as_ref().unwrap().file.text(), saved);
}
