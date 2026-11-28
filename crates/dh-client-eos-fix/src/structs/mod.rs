pub mod patch;
pub mod proxy;

pub use patch::{
    AddLobbyAttributePrivateUriSpec, BytePatch, OnDestroyClearStartedSpec, OnJoinResetUriSpec,
    OnParticipantsKeepMembersSpec, OwnerResetTrampolineSpec, PatchOutcome, PatchReport,
    PostUpdateUriResetSpec, SetLobbyAttributesMaxLenSpec, SetUriStartTimeTrampolineSpec,
    TrampolineError,
};
#[cfg(windows)]
pub use patch::{OwnedVirtualPage, VirtualProtectGuard};
pub use proxy::ProxyExportSpec;
