//! Struct, enum, and FFI type definitions for `dh-client-voice`.

pub mod dsp;
pub mod engine;
pub mod jitter;
pub mod opus;
pub mod patch;
pub mod proxy;
pub mod state;
pub mod ue4;
pub mod wasapi;

pub use dsp::{
    AgcLimiterState, BiquadHpfState, DspFrameResult, DspPipeline, NoiseFloorExpanderState,
    VadGateState, VocalRescueState,
};
pub use engine::{
    ClientCryptoRxOutcome, ClientCryptoState, ClientVoiceSession, DecodedPlayoutFrame,
    GameSocketEndpoint, PendingClientHandshake, RemotePeerVoice, TxCapturePipeline, VoiceRxState,
};
pub use jitter::{BufferedVoicePacket, JitterStats, PlayoutAction, SpeakerJitterBuffer};
pub use opus::{
    OpusApiTable, OpusDecodeFn, OpusDecoder, OpusDecoderCtlVoidFn, OpusDecoderGetSizeFn,
    OpusDecoderInitFn, OpusEncodeFn, OpusEncoder, OpusEncoderCtlSetIntFn, OpusEncoderCtlVoidFn,
    OpusEncoderGetSizeFn, OpusEncoderInitFn, OpusError, OpusGetVersionStringFn,
};
pub use patch::{
    DetourSpec, EosRecvGuardSpec, PatchOutcome, PatchReport, PendingSitePatch,
    StandardDetourBinding, TrampolineError, TrampolinePageBuilder,
};
pub use proxy::ProxyExportSpec;
pub use state::{MatchContext, SpeakerEntry};
pub use ue4::{
    BeforeRecvAudioRenderedFn, EngineLoopTickFn, FMemoryFreeFn, FString, FVoiceChatDeviceInfo,
    GetAudioMutedFn, GetDhPlayerStateFromUniqueIdFn, GetFirstLocalPcFn, GetGameWorldFn,
    GetInputDeviceInfoFn, GetLocalDhPlayerStateFn, GetNetDriverSocketFn,
    GetParticipantAudioEnergyFn, GetPrivateStaticClassFn, GetVoiceChatUserFn, GetWantsToTalkFn,
    IsInVoipRangeFn, IsParticipantSpeakingFn, IsPlayerInVoiceChatFn, ProcessMulticastDelegateFn,
    SetAudioInputVolumeFn, SetAudioMutedFn, SetWantsToTalkFn, SocketCloseFn, SocketRecvFromFn,
    SocketSendToFn, TArrayViewI16, UniqueNetIdIsValidFn, UniqueNetIdToStringFn,
};
pub use wasapi::{
    CaptureFrameFactory, CaptureFrameHandler, CaptureInitMode, LinearResampler,
    PreferredCaptureDevice, RenderReferenceRing, WasapiSampleFormat, WasapiSession,
    WasapiStreamFormat,
};
