//! AudioToolbox transport block. The inner RcBlock never leaves this module.
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_audio_toolbox::{AUHostTransportStateBlock, AUHostTransportStateFlags as State};
use rs_meter::Transport;

type HostBlock = dyn Fn(*mut State, *mut f64, *mut f64, *mut f64) -> Bool;
pub(crate) struct Host(RcBlock<HostBlock>);
#[expect(
    unsafe_code,
    reason = "The AU supplies its transport block for the render thread"
)]
// SAFETY: This specific block is supplied by AUAudioUnit explicitly for use on
// the audio thread. We copy it at allocation, use it exclusively during render,
// and release it only after the host stops rendering.
unsafe impl Send for Host {}
#[expect(
    unsafe_code,
    reason = "Only an exclusive engine borrow can invoke the block"
)]
// SAFETY: A shared reference exposes no operations. Calling the block requires
// an exclusive borrow of Host, enforced by the non-blocking Engine guard.
unsafe impl Sync for Host {}

impl Host {
    /// # Safety
    /// The block must come from the allocating AU, remain valid while copied,
    /// and permit invocation on the render thread until resources are released.
    #[expect(
        unsafe_code,
        reason = "Retain the AU transport block during allocation"
    )]
    pub(crate) unsafe fn retain(callback: AUHostTransportStateBlock) -> Option<Self> {
        // SAFETY: The live AU lends its transport block here. Null means no transport.
        unsafe { callback.as_ref() }.map(|block| Self(block.copy()))
    }

    pub(super) fn state(&mut self) -> Transport {
        let mut flags = State::empty();
        let mut sample = 0.;
        let mut start = 0.;
        let mut end = 0.;
        if !self
            .0
            .call((&mut flags, &mut sample, &mut start, &mut end))
            .as_bool()
        {
            Transport::Free
        } else if flags.contains(State::Moving) {
            Transport::Playing
        } else if sample > 0. {
            Transport::Stopped
        } else {
            Transport::Free
        }
    }
}
