//! One host `Barrier` call per list, made when the list closes, out of what the
//! list recorded during the frame (`LARP_BARRIER_COALESCE=0` keeps a call per
//! title call instead).
//!
//! A title's frame records its barrier groups by calling `Barrier` a few times:
//! one global barrier ALL / COMMON to ALL / COMMON before its passes, reads and
//! writes of individual textures in between (each a group of one entry). Each of
//! those calls is a submission point for the driver, whose cost is in the call
//! whatever the barriers say, and the console title (which drives textures
//! through enhanced barriers alone) makes many of them per frame.
//!
//! What a list recorded is one sequence: a barrier call's entries are ordered
//! before whatever a later call's entries say, and calling `Barrier` twice in a
//! row is the same as calling it once with both groups. So the calls of a list
//! may be kept and given to the driver together, when the work that would have
//! stood between them has run: at the list's close. The list records nothing
//! else into itself while it is open, so nothing is left out of the order that
//! way; the calls' order is kept, entries as they were read.
//!
//! Kept only while it cannot grow without bound: past what one call may carry
//! the kept calls are given to the driver as they come, as many as the host's
//! limit for a call lets, so a list that neither closes nor holds back stops
//! keeping.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

/// The most entries of one kind one call may carry: the host's
/// `D3D12_MAX_BARRIERS_PER_SUBMIT_PER_COMMAND_LIST`.
pub(crate) const MOST_PER_CALL: usize = 32;

/// What a list keeps of its barrier calls until it closes.
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) globals: Vec<crate::barriers::Global>,
    pub(crate) textures: Vec<crate::barriers::Texture>,
}

impl Kept {
    pub(crate) fn is_empty(&self) -> bool {
        self.globals.is_empty() && self.textures.is_empty()
    }

    /// Whether what is kept still fits calls of [`MOST_PER_CALL`] entries each.
    pub(crate) fn fits(&self) -> bool {
        self.globals.len() <= MOST_PER_CALL && self.textures.len() <= MOST_PER_CALL
    }

    /// Empties what is kept (a recording cut before its close).
    pub(crate) fn clear(&mut self) {
        self.globals.clear();
        self.textures.clear();
    }

    /// Joins a call's `globals` and `textures` to what is kept, in their order.
    pub(crate) fn join(&mut self, globals: &[crate::barriers::Global], textures: &[crate::barriers::Texture]) {
        self.globals.extend_from_slice(globals);
        self.textures.extend_from_slice(textures);
    }
}

thread_local! {
    /// The list whose barrier calls are being recorded, while one is
    /// ([`into`]).
    static INTO: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Keeps the barrier calls recorded while `list` is the list being served
/// (`crate::barriers::title_groups`, `crate::barriers::wait`) for its close,
/// and gives them to the driver now when they are not to be kept
/// ([`Kept::fits`] past, a list's own lists: `None`).
pub(crate) fn into<R>(list: Option<&crate::host::HostList>, serve: impl FnOnce() -> R) -> R {
    let was = INTO.with(|c| c.get());
    INTO.with(|c| c.set(list.map(|l| std::ptr::from_ref(l).cast::<u8>() as usize)));
    let out = serve();
    INTO.with(|c| c.set(was));
    out
}

/// Keeps the layer's own call into the title list `list` (`record_textures`
/// into a list the title made), among the title's calls and in order.
pub(crate) fn into_host(list: &ID3D12GraphicsCommandList, serve: impl FnOnce()) {
    // SAFETY: a `List` (the title's lists, `crate::list`) begins with its
    //    `Object`, so `crate::object::This` names it. A list the layer made of
    //    its own is not one, and is served without keeping.
    let host = crate::list::host_list(windows::core::Interface::as_raw(list) as crate::object::This);
    into(host, serve);
}

/// The list barrier calls are being recorded into, when calls are being kept
/// for its close.
pub(crate) fn into_list<'a>() -> Option<&'a crate::host::HostList> {
    if !on() {
        return None;
    }
    let at = INTO.with(|c| c.get())?;
    // SAFETY: the pointer names a list that outlives the call serve recorded
    //    in (`into` holds it for the whole of it).
    Some(unsafe { &*(at as *const crate::host::HostList) })
}

/// Whether barrier calls are kept for the list's close.
#[inline]
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_BARRIER_COALESCE", "one Barrier call per list")
}

/// Gives the driver everything `kept` holds, as calls of [`MOST_PER_CALL`]
/// entries each, and empties it.
///
/// SAFETY: `list7` is open.
pub(crate) unsafe fn flush(list7: &ID3D12GraphicsCommandList7, kept: &mut Kept) {
    let mut globals = std::mem::take(&mut kept.globals);
    let mut textures = std::mem::take(&mut kept.textures);
    let mut g = 0;
    let mut t = 0;
    while g < globals.len() || t < textures.len() {
        let gs = globals.len() - g;
        let ts = textures.len() - t;
        if gs == 0 || (ts != 0 && gs > MOST_PER_CALL) {
            let n = ts.min(MOST_PER_CALL);
            unsafe { crate::barriers::record(list7, &[], &textures[t..t + n]) };
            t += n;
        } else {
            let n = gs.min(MOST_PER_CALL);
            unsafe { crate::barriers::record(list7, &globals[g..g + n], &[]) };
            g += n;
        }
    }
    globals.clear();
    textures.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn global() -> crate::barriers::Global {
        crate::barriers::FULL
    }

    /// A texture barrier of the test's own: no texture (its fields are the
    /// module's, and only how many are kept is tested here).
    fn texture() -> crate::barriers::Texture {
        // SAFETY: a barrier of no texture, as a keep of the vector never reads.
        unsafe { std::mem::zeroed() }
    }

    #[test]
    fn joins_in_the_order_the_calls_came() {
        let mut kept = Kept::default();
        kept.join(&[global()], &[]);
        kept.join(&[], &[texture()]);
        kept.join(&[global()], &[texture()]);
        assert_eq!(kept.globals.len(), 2);
        assert_eq!(kept.textures.len(), 2);
        assert!(kept.fits());
    }

    #[test]
    fn a_call_past_the_limit_is_not_kept() {
        let mut kept = Kept::default();
        kept.join(&[], &vec![texture(); MOST_PER_CALL]);
        assert!(kept.fits());
        kept.join(&[], &[texture()]);
        assert!(!kept.fits());
    }
}