//! Cards without mesh shaders (GTX 10 / Pascal, GTX 9 / Maxwell, Volta):
//! the mesh shader patch's `d3d12.dll` beside `larp.exe`.
//!
//! The title draws its world with mesh shaders. A card without them has
//! every mesh pipeline refused (`crate::pipeline::host`), and nothing of
//! the world is drawn. The mesh shader patch (a GPL-3.0 build of
//! JimmyMcThiccus/ff7-rebirth-mesh-shaderless-patch, the one AMRIATO ships
//! beside its exe: `d3d12.dll` plus its `meshemu\` folder with
//! `tools\meshemu-conv.exe`) sits in front of Windows' `d3d12.dll`, reports
//! mesh shaders, and runs each mesh draw as a compute pass that writes an
//! index buffer, a barrier, and an indexed draw whose vertex shader is the
//! mesh program again: three steps that each wait for the one before, for
//! every mesh draw, thousands of times a frame. The patch is loaded before
//! ours by the usual DLL search (the exe's folder first) and keeps the
//! Agility SDK export of `larp.exe` working, since it forwards to the
//! system `d3d12.dll`.
//!
//! What this module adds:
//! * knowing that the patch is there: the log says so, a refused mesh
//!   pipeline says where to put the patch, and the GPU hangs measured on a
//!   GTX 1080 under that patch are avoided ([`pascal_left_out`]);
//! * the patch's "corner" draws for indirect mesh dispatches (ported from
//!   AMRIATO 0.8q, `victory-gpu` `meshemu.rs` and `indirect::batch`). For
//!   most programs the patch has a conversion to one vertex shader run per
//!   corner of each primitive slot, so a mesh dispatch becomes
//!   `DrawInstanced(vertices, groups)`, one step that waits for nothing. A
//!   direct dispatch the patch converts itself. An indirect one it cannot:
//!   the group count is in a buffer, and a draw record is four words where
//!   a mesh record is three. So [`Batch`] converts the records on the card,
//!   many executions per pass and one wait per pass, and the execution is
//!   recorded with a draw signature while the mesh pipeline is bound: the
//!   patch puts its corner pipeline there. `LARP_MESH_CORNER=0`: not asked,
//!   every mesh draw goes the patch's three-step way.

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{Interface, s};

use crate::host::{HostList, host};

/// The patch's module: the `d3d12.dll` beside the exe, by its full path
/// (the patch loads Windows' own `d3d12.dll` too, under the same name).
/// Asked once the device is made, long after the patch is loaded.
fn export(name: &std::ffi::CStr) -> Option<usize> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let beside = std::env::current_exe().ok()?.with_file_name("d3d12.dll");
    let wide: Vec<u16> = beside.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a module of this process by its full path (no reference
    // taken); a plain export lookup.
    unsafe {
        let module = GetModuleHandleW(wide.as_ptr());
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name.as_ptr().cast()).map(|f| f as usize)
    }
}

/// Whether the loaded `d3d12.dll` is the mesh shader patch (it exports
/// `MeshemuSkips`). Asked once the device is made.
pub(crate) fn patch() -> bool {
    static PATCH: OnceLock<bool> = OnceLock::new();
    *PATCH.get_or_init(|| {
        let found = export(c"MeshemuSkips").is_some();
        tracing::info!(
            patch = found,
            "mesh shaders: the mesh shader patch's d3d12.dll (cards without mesh shaders) is {}",
            if found { "loaded: mesh draws are emulated" } else { "not loaded" }
        );
        found
    })
}

/// Compute programs that hung a GTX 1080 under the mesh shader patch at the
/// same points of the story in every run ("Graphics TEX Exception: TEX
/// LAYOUT", nvlddmkm event 13, DEVICE_HUNG): the prison cutscene about 70 s
/// in, and the robbery about 13 minutes in. Measured with AMRIATO 0.8q on
/// 2026-12-04; nothing was seen missing without them over 25 minutes.
/// Their neighbour `9146291b38ea9ce1` must stay: without it the characters'
/// bodies are not drawn.
const PASCAL_HANGS: [&str; 2] = ["0452fc2d2e2fc4c3", "fc5e66f8f873d3bb"];

/// Whether `hash` is one of [`PASCAL_HANGS`] and is left out: only with the
/// mesh shader patch loaded (the cards that need it are the cards these
/// hang), unless `LARP_PASCAL_HANGS=1` keeps them.
pub(crate) fn pascal_left_out(hash: &str) -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    if *KEEP.get_or_init(|| std::env::var_os("LARP_PASCAL_HANGS").is_some_and(|v| v == "1")) {
        return false;
    }
    PASCAL_HANGS.iter().any(|h| h.eq_ignore_ascii_case(hash)) && patch()
}

type Ask = unsafe extern "C" fn(*mut std::ffi::c_void) -> u32;

/// The patch's `MeshemuCorner`, once its module is loaded; none without the
/// patch, with an older one, or with `LARP_MESH_CORNER=0`.
fn ask() -> Option<Ask> {
    static FOUND: OnceLock<usize> = OnceLock::new();
    let found = *FOUND.get_or_init(|| {
        if std::env::var_os("LARP_MESH_CORNER").is_some_and(|v| v == "0") || !patch() {
            return 0;
        }
        let f = export(c"MeshemuCorner").unwrap_or(0);
        tracing::info!(
            found = f != 0,
            "indirect mesh draws in one step where the mesh shader patch has a corner conversion (its \
             meshemu\\corner.txt; LARP_MESH_CORNER=0: not asked)"
        );
        f
    });
    // SAFETY: the address of the export, of that type.
    (found != 0).then(|| unsafe { std::mem::transmute::<usize, Ask>(found) })
}

/// The vertices a group of `pso`'s corner draw, 0 if the patch draws it the
/// three-step way (no patch, no conversion yet, or switched off).
pub(crate) fn corner(pso: &ID3D12PipelineState) -> u32 {
    match ask() {
        // SAFETY: the patch's function, with a pipeline it made.
        Some(f) => unsafe { f(pso.as_raw()) },
        None => 0,
    }
}

/// Conversion passes since startup. Per-draw totals live in the draw shards.
static PASSES: AtomicU64 = AtomicU64::new(0);

/// The jobs of one pass.
const JOBS: u32 = 256;
/// The upload table starts with a count padded to 16 bytes.
const JOB_WORDS: usize = 3;
const TABLE: u64 = 16 + 4 * JOB_WORDS as u64 * JOBS as u64;
/// The bytes of a converted record's place: one draw record.
pub(crate) const SLOT: u32 = 16;
/// The host copies one pass can read.
const SOURCES: usize = 4;

// Record one observation per retired CPU batch. A draw can reuse a slot,
// so the number of draws alone cannot tell us how full the table was.
static BATCH_SIZES: [AtomicU64; JOBS as usize + 1] = [const { AtomicU64::new(0) }; JOBS as usize + 1];

impl Drop for Batch {
    fn drop(&mut self) {
        if crate::cardzones::times() {
            BATCH_SIZES[self.known.entries.len()].fetch_add(1, Ordering::Relaxed);
        }
        recycle_entries(std::mem::take(&mut self.known.entries));
    }
}

/// Batches, distinct jobs, available slots, and full batches since the
/// last report. Read each bucket once so a concurrent retirement belongs
/// to just one window, including all its jobs.
pub(crate) fn take_batches() -> [u64; 4] {
    batch_totals(BATCH_SIZES.iter().map(|n| n.swap(0, Ordering::Relaxed)))
}

fn batch_totals(counts: impl Iterator<Item = u64>) -> [u64; 4] {
    let mut totals = [0; 4];
    for (size, count) in counts.enumerate() {
        totals[0] += count;
        totals[1] += count * size as u64;
        totals[2] += count * u64::from(JOBS);
        if size == JOBS as usize {
            totals[3] = count;
        }
    }
    totals
}

/// Each job supplies the source index, input word offset and vertices per group.
/// Thread i writes draw record i, including when that record draws nothing.
/// A record over the most a dispatch runs is a slot the title has not
/// filled (it leaves all ones there): it draws nothing, as the argument
/// clamp makes it (`crate::indirect`). Mesh dispatches of the console's are
/// one-dimensional. Written for both compilers `D3DCompile` may be (no
/// byte-address methods, no embedded root signature).
const SOURCE: &str = r#"
StructuredBuffer<uint> src0 : register(t0);
StructuredBuffer<uint> src1 : register(t1);
StructuredBuffer<uint> src2 : register(t2);
StructuredBuffer<uint> src3 : register(t3);
StructuredBuffer<uint> jobs : register(t4);
RWStructuredBuffer<uint> dst : register(u0);
uint load(uint source, uint at) {
    if (source == 0) return src0[at];
    if (source == 1) return src1[at];
    if (source == 2) return src2[at];
    return src3[at];
}
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint count = jobs[0];
    if (id.x >= count) {
        return;
    }
    uint at = 4u + id.x * 3u;
    uint source = jobs[at];
    uint word = jobs[at + 1u];
    uint vertices = jobs[at + 2u];
    uint place = id.x * 4u;
    uint x = load(source, word);
    uint y = load(source, word + 1u);
    uint z = load(source, word + 2u);
    if (x > 65535u) {
        x = 0;
    }
    uint groups = x * min(y, 1u) * min(z, 1u);
    dst[place] = groups == 0 ? 0 : vertices;
    dst[place + 1u] = groups;
    dst[place + 2u] = 0;
    dst[place + 3u] = 0;
}
"#;

// A consecutive run has one signature, source, PSO and binding state.
// Preserve ordering even with holes. Each lane ranks itself by the live
// bits below it. The count occupies the word immediately after the records.
pub(crate) const RUN_LIMIT: usize = 64;
static RUNS: AtomicU64 = AtomicU64::new(0);
static MERGED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn note_run(count: usize) {
    RUNS.fetch_add(1, Ordering::Relaxed);
    MERGED.fetch_add(count as u64, Ordering::Relaxed);
}

pub(crate) fn take_runs() -> (u64, u64) {
    (RUNS.swap(0, Ordering::Relaxed), MERGED.swap(0, Ordering::Relaxed))
}
const COMPACT: &str = r#"
cbuffer Params : register(b0) { uint count; uint vertices; };
StructuredBuffer<uint> src : register(t0);
RWStructuredBuffer<uint> dst : register(u0);
groupshared uint live[2];
[numthreads(64, 1, 1)]
void main(uint i : SV_GroupIndex) {
    if (i < 2) live[i] = 0;
    GroupMemoryBarrierWithGroupSync();
    uint groups = 0;
    uint bit = 1u << (i & 31u);
    if (i < count) {
        uint x = src[3*i];
        groups = x <= 65535u && src[3*i+1] && src[3*i+2] ? x : 0;
        if (groups) InterlockedOr(live[i >> 5], bit);
    }
    GroupMemoryBarrierWithGroupSync();
    if (i == 0) dst[count * 4] = countbits(live[0]) + countbits(live[1]);
    if (groups) {
        uint rank = countbits(live[i >> 5] & (bit - 1u));
        if (i >= 32) rank += countbits(live[0]);
        dst[rank*4] = vertices;
        dst[rank*4+1] = groups;
        dst[rank*4+2] = 0;
        dst[rank*4+3] = 0;
    }
}
"#;

pub(crate) struct CompactRun {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) base: u64,
    pub(crate) count_at: u64,
}

pub(crate) fn compact_run(
    list: &HostList, source: u64, vertices: u32, count: usize,
) -> Option<CompactRun> {
    if !(2..=RUN_LIMIT).contains(&count) || !source.is_multiple_of(4) || vertices == 0 {
        return None;
    }
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    let pass = PASS.get_or_init(|| make(true).ok()).as_ref()?;
    let bytes = count as u64 * u64::from(SLOT);
    let (buffer, base) = list.indirect_slot(bytes + 16)?;
    crate::cardzones::own(list, crate::cardzones::MESH_CONVERSION);
    list.note_gpu_work();
    // SAFETY: the caller holds the complete source range on the list.
    // The records and count are in a fresh, disjoint scratch allocation.
    unsafe {
        let l = &list.list;
        l.SetComputeRootSignature(&pass.root);
        l.SetPipelineState(&pass.pso);
        l.SetComputeRootShaderResourceView(0, source);
        l.SetComputeRootUnorderedAccessView(1, buffer.GetGPUVirtualAddress() + base);
        l.SetComputeRoot32BitConstants(2, 2, [count as u32, vertices].as_ptr().cast(), 0);
        l.Dispatch(1, 1, 1);
    }
    crate::barriers::clamp_after(list, &buffer);
    list.bump_indirect_epoch();
    Some(CompactRun { buffer, base, count_at: base + bytes })
}

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass() -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| match make(false) {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!(error = %e, "corner draws: the conversion pass is not made; indirect mesh draws go the three-step way");
            None
        }
    })
    .as_ref()
}

fn make(compact: bool) -> windows::core::Result<Pass> {
    let source = if compact { COMPACT } else { SOURCE };
    let device = &host().ok_or_else(windows::core::Error::empty)?.device;
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; out pointers ours.
    let compiled = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("corner"),
            None,
            None,
            s!("main"),
            s!("cs_5_1"),
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = compiled {
        if let Some(errors) = errors {
            // SAFETY: the blob's own bytes.
            let text = unsafe {
                std::slice::from_raw_parts(errors.GetBufferPointer().cast::<u8>(), errors.GetBufferSize())
            };
            tracing::warn!("corner draws: the pass did not compile: {}", String::from_utf8_lossy(text));
        }
        return Err(e);
    }
    let code = code.ok_or_else(windows::core::Error::empty)?;
    let srv = |register| crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, register);
    let out = crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0);
    let root = if compact {
        crate::host::root_signature_from_params(device, &[srv(0), out, crate::host::root_param_constants(0, 2)])?
    } else {
        crate::host::root_signature_from_params(device, &[srv(0), srv(1), srv(2), srv(3), srv(4), out])?
    };
    // SAFETY: the blob's own bytes.
    unsafe {
        let bytes = std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize());
        let pso = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
            ..Default::default()
        })?;
        Ok(Pass { root, pso })
    }
}

// A batch reads the triggering buffer and at most three other recent
// buffers. Keep weak references so the cache cannot pin retired shadows.
static RECENT: Mutex<[Weak<crate::shadow::Shadow>; SOURCES]> = Mutex::new([const { Weak::new() }; SOURCES]);

fn recent<T>(copies: &mut [Weak<T>; SOURCES], first: &Arc<T>) -> [Option<Arc<T>>; SOURCES - 1] {
    let mut previous = std::mem::take(copies).into_iter();
    copies[0] = Arc::downgrade(first);
    std::array::from_fn(|i| {
        for weak in previous.by_ref() {
            if weak.ptr_eq(&copies[0]) {
                continue;
            }
            if let Some(copy) = weak.upgrade() {
                copies[i + 1] = weak;
                return Some(copy);
            }
        }
        None
    })
}

/// The records converted by one pass: its table in upload memory, which the
/// CPU goes on filling while the list is recorded (the pass is as wide as
/// the table, its threads past the count do nothing), and where the
/// converted records are.
pub(crate) struct Batch {
    /// Only this recording owns the upload pointer and the scratch slots.
    pub(crate) list_id: u64,
    /// The table (CPU address, [`TABLE`] bytes, alive until the list's
    /// reset).
    table: usize,
    /// The buffer and the offset of the first converted record.
    pub(crate) scratch: ID3D12Resource,
    base: u64,
    /// The host copies the pass reads, by number (0: none).
    sources: [u64; SOURCES],
    known: Jobs,
}

// Split each former bucket in two using the next hash bit. Keep a distinct
// empty head even at capacity: a miss must never follow slot 255's chain
// in another bucket. These heads are local to CPU command recording.
const BUCKETS: usize = 128;
struct Jobs {
    heads: [u16; BUCKETS],
    entries: Vec<Job>,
}

// CPU lookup only. The source slot and chain link share four bytes;
// the input offset and vertex count retain their full range.
#[derive(Clone, Copy)]
struct Job {
    word: u32,
    vertices: u32,
    source: u16,
    next: u16,
}

thread_local! {
    // One spare allocation per retiring thread, never a Batch, COM hold,
    // list pointer or GPU upload. Nested recordings own distinct vectors.
    static SPARE_JOBS: std::cell::Cell<Option<Vec<Job>>> = const { std::cell::Cell::new(None) };
}

fn recycle_entries(mut entries: Vec<Job>) {
    if entries.capacity() <= JOBS as usize {
        // Job is plain data. Reset the length once, after occupancy was
        // counted. A thread already tearing down simply drops the vector.
        entries.clear();
        let _ = SPARE_JOBS.try_with(|slot| slot.set(Some(entries)));
    }
}

impl Jobs {
    fn new() -> Self {
        Self::new_or(|| Vec::with_capacity(32))
    }

    fn new_or(fresh: impl FnOnce() -> Vec<Job>) -> Self {
        let entries = SPARE_JOBS.try_with(std::cell::Cell::take).ok().flatten().unwrap_or_else(fresh);
        // No links into a previous table: only slot() can publish a link,
        // after pushing all fields of a new entry.
        Self { heads: [0; BUCKETS], entries }
    }

    fn bucket(source: u32, word: u32, vertices: u32) -> usize {
        const { assert!(BUCKETS.is_power_of_two() && JOBS <= u16::MAX as u32) };
        let hash = (word ^ vertices.rotate_left(13) ^ source).wrapping_mul(0x9e3779b9);
        (hash >> (u32::BITS - BUCKETS.ilog2())) as usize
    }

    /// The slot and whether its upload record still needs to be written.
    fn slot(&mut self, key: (u32, u32, u32)) -> Option<(usize, bool)> {
        let (source, word, vertices) = key;
        let head = &mut self.heads[Self::bucket(source, word, vertices)];
        let source = u16::try_from(source).ok()?;
        // A one-based null link becomes usize::MAX. The bounds check in
        // get() also terminates the chain, including on an empty table.
        let mut index = usize::from(*head).wrapping_sub(1);
        while let Some(job) = self.entries.get(index) {
            if job.word == word && job.vertices == vertices && job.source == source {
                return Some((index, false));
            }
            index = usize::from(job.next).wrapping_sub(1);
        }
        let index = self.entries.len();
        if index == JOBS as usize {
            return None;
        }
        self.entries.push(Job { word, vertices, source, next: *head });
        *head = (index + 1) as u16;
        Some((index, true))
    }
}

// SAFETY: the table is the list's own upload memory; D3D12 objects are
// free-threaded. A batch lives in the draw state of one list.
unsafe impl Send for Batch {}

impl Batch {
    /// Opens a batch in `list`: records the pass, which converts the
    /// records of the executions recorded after it, of `first`'s host copy
    /// and of the recent ones. Replaces the list's compute root signature
    /// and pipeline (the caller binds its own after). `None` without the
    /// pass, or without room.
    pub(crate) fn open(list: &HostList, first: &std::sync::Arc<crate::shadow::Shadow>) -> Option<Batch> {
        let p = pass()?;
        // t4 is a StructuredBuffer<uint> root SRV, not a 256-byte-aligned CBV.
        const { assert!(TABLE.is_multiple_of(16)) };
        let (_, _, jobs_gpu, jobs) = list.scratch_words((TABLE / 4) as usize)?;
        let (scratch, base) = list.indirect_slot(u64::from(JOBS) * u64::from(SLOT))?;
        // Shadow captures the buffer's GPU base at creation.
        let aligned = |at: u64| at.is_multiple_of(4).then_some(at);
        // A source there is none of is the first again, which no job names.
        let mut ids = [0u64; SOURCES];
        let mut sources = [aligned(first.gpu(first.span().0))?; SOURCES];
        ids[0] = first.id();
        let others = recent(&mut RECENT.lock().unwrap_or_else(|e| e.into_inner()), first);
        for (i, copy) in others.into_iter().flatten().enumerate() {
            if let Some(at) = aligned(copy.gpu(copy.span().0)) {
                list.keep(&copy.buffer);
                (ids[i + 1], sources[i + 1]) = (copy.id(), at);
            }
        }
        // SAFETY: the list's own upload memory, written before it runs.
        unsafe { jobs.cast::<u32>().write_volatile(0) };
        // SAFETY: the list owns the scratch buffer.
        let out = aligned(unsafe { scratch.GetGPUVirtualAddress() })? + base;
        // The next draw's bind starts its own zone, even on a repeated PSO.
        crate::cardzones::own(list, crate::cardzones::MESH_CONVERSION);
        // SAFETY: an open list; our root signature and pipeline; live
        // buffers. The sources are read in the common state, ordered after
        // their writers by the title's barrier to execute-indirect (widened
        // to compute reads, `crate::barriers`); the place is the list's
        // indirect scratch, which no earlier execution of the list fetches
        // (`HostList::indirect_slot`).
        unsafe {
            let l = &list.list;
            l.SetComputeRootSignature(&p.root);
            l.SetPipelineState(&p.pso);
            for (i, source) in sources.into_iter().enumerate() {
                l.SetComputeRootShaderResourceView(i as u32, source);
            }
            l.SetComputeRootShaderResourceView(4, jobs_gpu);
            l.SetComputeRootUnorderedAccessView(5, out);
            l.Dispatch(JOBS / 64, 1, 1);
        }
        // The conversion writes only this list's scratch. Order its UAV
        // writes before indirect fetches without touching other resources.
        crate::barriers::clamp_after(list, &scratch);
        // Keep invalidating cached rectangle arguments across mesh passes.
        list.bump_indirect_epoch();
        let passes = PASSES.fetch_add(1, Ordering::Relaxed) + 1;
        if passes.is_power_of_two() || passes.is_multiple_of(50_000) {
            let drawn = crate::draw::corner_draws();
            tracing::info!(
                passes,
                drawn,
                per_pass = %format!("{:.1}", drawn as f64 / passes as f64),
                "corner draws: indirect mesh records converted on the card, one wait a pass"
            );
        }
        Some(Batch { list_id: list.id(), table: jobs as usize, scratch, base, sources: ids, known: Jobs::new() })
    }

    /// Where, in [`Batch::scratch`], the draw record of the mesh record at
    /// `offset` of the host copy `id` is once the pass has run, drawn as
    /// `vertices` vertices an instance and an instance a group: a job is
    /// added if there is none. `None` if the pass cannot read that copy or
    /// has no room left.
    pub(crate) fn place(&mut self, id: u64, offset: u64, vertices: u32) -> Option<u64> {
        let source = self.sources.iter().position(|&s| s == id)? as u32;
        let word = u32::try_from(offset / 4).ok().filter(|_| offset.is_multiple_of(4))?;
        word.checked_add(3)?;
        let key = (source, word, vertices);
        let place = |i: usize| self.base + i as u64 * u64::from(SLOT);
        let (i, fresh) = self.known.slot(key)?;
        if !fresh {
            return Some(place(i));
        }
        let table = self.table as *mut u32;
        // SAFETY: inside the table: fewer than [`JOBS`] jobs before it
        // ([`Batch::open`]).
        unsafe {
            let to = table.add(4 + JOB_WORDS * i);
            to.write_volatile(source);
            to.add(1).write_volatile(word);
            to.add(2).write_volatile(vertices);
            table.write_volatile(i as u32 + 1);
        }
        Some(place(i))
    }
}

#[cfg(test)]
mod tests {
    use super::{BUCKETS, JOBS, PASCAL_HANGS, SLOT, TABLE};

    #[test]
    fn occupancy_counts_empty_partial_and_full_tables() {
        let mut counts = [0; JOBS as usize + 1];
        assert_eq!(super::batch_totals(counts.into_iter()), [0; 4]);
        counts[0] = 1;
        counts[80] = 3;
        counts[JOBS as usize] = 2;
        assert_eq!(super::batch_totals(counts.into_iter()), [6, 752, 1536, 2]);
    }

    #[test]
    fn recent_sources_promote_skip_expired_and_evict_in_order() {
        use std::sync::Arc;
        let mut copies = Default::default();
        let [a, b, c, d, e] = [1, 2, 3, 4, 5].map(Arc::new);
        let mut update = |first: &Arc<i32>| super::recent(&mut copies, first).map(|p| p.map(|x| *x));
        assert_eq!(update(&a), [None; 3]);
        assert_eq!(update(&b), [Some(1), None, None]);
        assert_eq!(update(&a), [Some(2), None, None]);
        drop(b);
        assert_eq!(update(&c), [Some(1), None, None]);
        update(&d);
        update(&e);
        assert_eq!(update(&a), [Some(5), Some(4), Some(3)]);
        assert_eq!(update(&Arc::new(6)), [Some(1), Some(5), Some(4)]);
        assert_eq!(update(&c), [Some(1), Some(5), Some(4)]);
    }

    #[test]
    fn the_hangs_are_shader_hashes() {
        for h in PASCAL_HANGS {
            assert_eq!(h.len(), 16);
            assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn compact_jobs_preserve_source_and_full_width_fields() {
        assert_eq!(size_of::<super::Job>(), 12);
        let mut jobs = super::Jobs::new();
        let keys = [
            (0, u32::MAX - 3, u32::MAX),
            (3, u32::MAX - 3, u32::MAX),
            (3, 0xfffc, u32::MAX),
            (3, u32::MAX - 3, 0xffff),
        ];
        for fresh in [true, false] {
            for (i, key) in keys.into_iter().enumerate() {
                assert_eq!(jobs.slot(key), Some((i, fresh)));
            }
        }
    }

    #[test]
    fn batch_jobs_keep_the_first_slot_even_after_collisions_and_saturation() {
        let mut jobs = super::Jobs::new();
        let key = |i: u32| (i % 4, (i / 12) * 4, 128 * (1 + (i / 4) % 3));
        for i in 0..JOBS {
            assert_eq!(jobs.slot(key(i)), Some((i as usize, true)));
        }
        assert_eq!(jobs.slot(key(JOBS)), None);
        for i in (0..JOBS).rev() {
            assert_eq!(jobs.slot(key(i)), Some((i as usize, false)));
        }
    }

    #[test]
    fn saturated_chain_does_not_capture_empty_buckets() {
        use super::Jobs;
        let mut jobs = Jobs::new();
        let mut keys = (0..u32::MAX).filter(|&word| Jobs::bucket(0, word, 96) == 0);
        let mut words = Vec::new();
        for i in 0..JOBS {
            let word = keys.next().unwrap();
            words.push(word);
            assert_eq!(jobs.slot((0, word, 96)), Some((i as usize, true)));
        }
        assert_eq!(jobs.heads[0], JOBS as u16);
        assert!(jobs.heads[1..].iter().all(|&link| link == 0));
        let miss = (0..u32::MAX).find(|&word| Jobs::bucket(0, word, 96) != 0).unwrap();
        assert_eq!(jobs.slot((0, miss, 96)), None);
        assert_eq!(jobs.slot((0, keys.next().unwrap(), 96)), None);
        for (i, word) in words.into_iter().enumerate() {
            assert_eq!(jobs.slot((0, word, 96)), Some((i, false)));
        }
    }

    #[test]
    fn batch_lookup_matches_linear_first_occurrence() {
        use super::Jobs;
        for seed in 0..48u32 {
            let mut jobs = Jobs::new();
            let mut reference = Vec::new();
            let mut x = seed;
            for step in 0..768 {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let key = if step > 0 && step % 3 == 0 {
                    reference[x as usize % reference.len()]
                } else {
                    (x % 4, x & !3, x.rotate_left(7))
                };
                let expected = if let Some(i) = reference.iter().position(|v| *v == key) {
                    Some((i, false))
                } else if reference.len() == JOBS as usize {
                    None
                } else {
                    reference.push(key);
                    Some((reference.len() - 1, true))
                };
                assert_eq!(jobs.slot(key), expected);
            }
            assert_eq!(jobs.entries.len(), JOBS as usize);
            assert_eq!(jobs.slot((65536, 0, 1)), None);
        }
    }

    #[test]
    fn job_spare_is_empty_and_exclusive_in_both_retirement_orders() {
        use super::{Jobs, recycle_entries};
        for outer_first in [false, true] {
            let key = (3, 40, 512);
            let mut outer = Jobs::new();
            let mut inner = Jobs::new();
            assert_ne!(outer.entries.as_ptr(), inner.entries.as_ptr());
            assert_eq!(outer.slot(key), Some((0, true)));
            assert_eq!(inner.slot(key), Some((0, true)));
            let (first, mut live) = if outer_first { (outer, inner) } else { (inner, outer) };
            let ptr = first.entries.as_ptr();
            recycle_entries(first.entries);
            let mut next = Jobs::new_or(|| panic!("spare lost"));
            assert_eq!(next.entries.as_ptr(), ptr);
            assert!(next.entries.is_empty());
            assert_eq!(next.heads, [0; BUCKETS]);
            assert_eq!(next.slot(key), Some((0, true)));
            assert_eq!(live.slot(key), Some((0, false)));
            recycle_entries(next.entries);
            let last = live.entries.as_ptr();
            recycle_entries(live.entries);
            // An oversize allocation cannot displace the bounded spare.
            recycle_entries(Vec::with_capacity(JOBS as usize + 1));
            let mut fresh = Jobs::new_or(|| panic!("bounded spare lost"));
            assert_eq!(fresh.entries.as_ptr(), last);
            assert_eq!(fresh.slot(key), Some((0, true)));
        }
    }

    const BATCHES: usize = 96;

    // Count explicit fresh vectors and capacity changes separately from
    // timing. These are Vec events, not calls to the system allocator.
    fn job_storage_events<const REUSE: bool>(n: u32) -> (usize, usize) {
        use super::{Jobs, SPARE_JOBS, recycle_entries};
        drop(SPARE_JOBS.with(std::cell::Cell::take));
        let mut warm = Jobs::new();
        for i in 0..n {
            assert_eq!(warm.slot((i % 4, 3 * i, 64)), Some((i as usize, true)));
        }
        recycle_entries(warm.entries);
        let (mut created, mut growth) = (0, 0);
        for _ in 0..BATCHES {
            let mut make = || {
                created += 1;
                Vec::with_capacity(32)
            };
            let mut jobs = if REUSE {
                Jobs::new_or(make)
            } else {
                Jobs { heads: [0; BUCKETS], entries: make() }
            };
            for i in 0..n {
                let cap = jobs.entries.capacity();
                assert_eq!(jobs.slot((i % 4, 3 * i, 64)), Some((i as usize, true)));
                growth += usize::from(jobs.entries.capacity() != cap);
            }
            if REUSE {
                recycle_entries(jobs.entries);
            }
        }
        (created, growth)
    }

    #[test]
    fn job_spare_avoids_warm_vector_creation_and_growth() {
        for n in [1, 8, 32, 33, 128, JOBS] {
            let (created, growth) = job_storage_events::<false>(n);
            assert_eq!(created, BATCHES);
            assert_eq!(growth != 0, n > 32);
            assert_eq!(job_storage_events::<true>(n), (0, 0));
        }
    }

    #[inline(never)]
    fn job_sample<const REUSE: bool>(n: u32) -> u128 {
        use super::{Jobs, recycle_entries};
        let mut sum = 0usize;
        let started = std::time::Instant::now();
        for _ in 0..BATCHES {
            let mut jobs = if REUSE {
                Jobs::new()
            } else {
                Jobs { heads: [0; BUCKETS], entries: Vec::with_capacity(32) }
            };
            for i in 0..n {
                sum += jobs.slot((i % 4, 3 * i, 64)).unwrap().0;
            }
            std::hint::black_box(&jobs);
            if REUSE {
                recycle_entries(jobs.entries);
            }
        }
        let elapsed = started.elapsed().as_nanos();
        assert_eq!(sum, BATCHES * n as usize * (n as usize - 1) / 2);
        elapsed
    }

    #[test]
    #[ignore = "optimized CPU comparison only; no GPU or proxy"]
    fn job_spare_cpu_pairs() {
        for n in [1, 8, 32, 33, 128, JOBS] {
            let old = job_storage_events::<false>(n);
            let new = job_storage_events::<true>(n);
            let mut pairs = [[0u128; 2]; 24];
            for round in 0usize..28 {
                let mut ns = [0u128; 2];
                for arm in [0, 1, 1, 0] {
                    let arm = arm ^ (round % 2);
                    ns[arm] += if arm == 0 { job_sample::<false>(n) } else { job_sample::<true>(n) };
                }
                if round >= 4 {
                    pairs[round - 4] = ns;
                }
            }
            let wins = pairs.iter().filter(|[a, b]| b < a).count();
            let median = |arm: usize| {
                let mut times = pairs.map(|p| p[arm]);
                times.sort_unstable();
                (times[11] + times[12]) as f64 / (4 * BATCHES) as f64
            };
            eprintln!(
                "MeshEmu CPU ns/batch ABBA/BAAB jobs={n} old={:.2} new={:.2} wins={wins}/24 \
                 fresh/growth per {BATCHES} batches={old:?}->{new:?} debug_assertions={}",
                median(0), median(1), cfg!(debug_assertions)
            );
        }
    }

    #[test]
    fn a_pass_covers_its_table() {
        assert_eq!(JOBS % 64, 0);
        assert_eq!(TABLE, 16 + 12 * u64::from(JOBS));
        assert_eq!(SLOT, 16);
    }
}
