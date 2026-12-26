/// Outcome counters reported by the Hell Manifest + crew-mesh startup preload pass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HellPreloadSummary {
    /// Number of Hell Manifest / skybox `UClass` assets loaded (`BP_HellManifestVFX_C`, `BP_SkyDome_C`).
    pub classes_loaded: usize,
    /// Number of `UParticleSystem` assets loaded (`0..=2`: `PS_HellSnow`, `PS_HellSun`).
    pub particle_systems_loaded: usize,
    /// Number of custom sky materials loaded (`MI_HellSky`).
    pub sky_materials_loaded: usize,
    /// Number of custom unlit crimson mist layer `UMaterialInstanceConstant`s loaded
    /// (`MI_HellFogVeil_Inner` inner `~15 m` ring, `MI_HellFogWall_Outer` outer `~21.5 m` ring, `0..=2`).
    pub curtain_materials_loaded: usize,
    /// Number of custom sky/sun textures loaded (`0..=3`: `T_HellSky_Panorama`, `T_HellSun_Core`,
    /// `T_HellSun_HaloSwirl`).
    pub sky_textures_loaded: usize,
    /// Number of `Widget3DPassThrough` / Black-Hole Sun overlay materials loaded (`0..=5`:
    /// `Widget3DPassThrough`, `MI_HellSkyFade`, `MI_HellSunCore`, `MI_HellSunHaloSwirl`,
    /// `MI_HellSunEmber`).
    pub sky_overlay_materials_loaded: usize,
    /// Number of skybox/sun overlay `UStaticMesh` assets loaded (`0..=2`: `SM_Fog_Sphere1`,
    /// `/Engine/BasicShapes/Plane`).
    pub sky_overlay_meshes_loaded: usize,
    /// Number of vanilla `PS_HellSnow` v2 particle materials loaded (`0..=3`: `M_LanternGlow`,
    /// `M_smoke_subUV_unlit`, `M_SnowFlake`).
    pub vanilla_materials_loaded: usize,
    /// Number of crew role `USkeletalMesh*` objects rooted from `PlayerRoleList (+0x3B8)`.
    pub role_meshes_rooted: usize,
    /// Number of Hell/role objects whose `RootSet` bit was newly flipped by this pass.
    pub newly_rooted: usize,
    /// Total wall-clock duration spent inside startup asset preloading (ms).
    pub elapsed_ms: u64,
}
