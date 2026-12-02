//! Build-embedded `DHV3` server static `X25519` identity constants (XOR-masked at rest).

include!(concat!(env!("OUT_DIR"), "/voice_identity_server.rs"));
