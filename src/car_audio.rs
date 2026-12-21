//! The engine-audio tables, decoded out of `SPEED2.EXE` and committed here.
//!
//! Underground 2 does not ship its car-to-sound mapping in any data file. It
//! is compiled in, exactly like the material slots, so the same rule
//! applies: it is **engine behaviour**, decoded offline from `SPEED2.EXE`
//! and committed as a table. The
//! runtime never reads the executable: it reads only the game's data files.
//!
//! The banks and Ginsu sets these rows name are ordinary shipped files under
//! `nfsu2/SOUND/`, and the runtime reads those directly at load, the same way
//! it reads `GEOMETRY.BIN`. Nothing about the audio is pre-baked.
//!
//! # Where the addresses came from
//!
//! `g_SND_ENGINE_DATA` at `0x7F0DE0` and `g_SND_DUAL_GINSU` at `0x7F1AA8`,
//! with five more tables, are published by the NFSU2CarSoundTuner project.
//! The executable puts `.data` at VA `0x7E8000` and file offset `0x3E8000`,
//! so for this section the virtual address is the file offset.
//!
//! # How this decode is known to be right
//!
//! Three checks, none of which was used to derive the layout:
//!
//! 1. **An outside transcription of car 12 matches field for field.**
//!    `GIN_Mustang_Drag.gin`, dual 1, decel 0, idle 6, 6509.0 / 750.0,
//!    18000 / 28000, threshold 135.0.
//! 2. **The Ginsu RPM bounds agree with the files on disk.**
//!    `DUAL_GINSU[5]` reads 1120 / 7012 and `GIN_240SX_Decel.gin`'s own
//!    header reads 1120.7 / 7012.4; `GIN_Bronco_DCL.gin` reads 4629 / 5747
//!    against 4629.2 / 5747.6. See `soundprobe`.
//! 3. **`max_rpm` agrees with the gearbox.** Car 18 is the 240SX at 7037.0
//!    against the 7000 rpm limiter `drivelineprobe` reads out of GlobalB,
//!    and car 0 reads 9229.0 against the highest `rpm_high` in all 84
//!    shipped Ginsu files, 9229.1.
//!
//! The 240SX is **car 18**.

/// One `g_SND_ENGINE_DATA` row: 76 bytes, 19 fields, 43 entries.
///
/// Field names follow the NFSU2CarSoundTuner transcription. The last three
/// are unnamed there and stay unnamed here rather than being guessed at.
pub struct EngineData {
    pub car_id: u32,
    /// Main RAM bank, e.g. `CAR_18_ENG_MB_EE.abk`.
    pub main_ram_bank: &'static str,
    /// Auxiliary bank, e.g. `CAR_18_ENG_MB_SPU.abk`.
    pub aux_ram_bank: &'static str,
    /// The acceleration Ginsu, e.g. `GIN_Nissan_240SX.gin`.
    pub ginsu_accel: &'static str,
    pub use_dual_ginsu: u32,
    /// Index into [`DUAL_GINSU`], not a file name.
    pub ginsu_decel_id: u32,
    pub accel_from_idle_id: u32,
    pub max_rpm: f32,
    pub min_rpm: f32,
    pub aems_vol: u32,
    pub ginsu_accel_vol: u32,
    pub accel_delta_rpm_threshold: f32,
    pub aems_mix_l_rpm: f32,
    pub ginsu_mix_l_rpm: f32,
    pub aems_mix_s_rpm: f32,
    pub ginsu_mix_s_rpm: f32,
    pub unk_float_1: f32,
    pub unk_float_2: f32,
    /// The engine voices' low-pass cutoff with the throttle shut, in Hz: the
    /// mixer `0x4701A0` reads this word (`+0x48`) as the bottom of a cutoff
    /// that opens to 24,000 with the throttle (`engine_audio::Muffler`).
    /// `unk_2` in the transcription.
    pub low_pass_floor_hz: u32,
}

/// One `g_SND_DUAL_GINSU` row: 52 bytes, 37 entries.
///
/// The two integer RPM values are the bounds the named `.gin` carries in its
/// own header at `+8` and `+12`, rounded down.
pub struct DualGinsu {
    pub ginsu_decel: &'static str,
    pub vol_low: u32,
    pub vol_high: u32,
    pub rpm_low: u32,
    pub rpm_high: u32,
    /// Eight floats whose meaning is not established.
    pub unknown: [f32; 8],
}

pub const ENGINE_DATA: [EngineData; 43] = [
    EngineData {
        car_id: 0,
        main_ram_bank: "CAR_00_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_00_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_HondaS2000_Church.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 3,
        accel_from_idle_id: 3,
        max_rpm: 9229.0,
        min_rpm: 1350.0,
        aems_vol: 18000,
        ginsu_accel_vol: 20000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.850000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 1,
        main_ram_bank: "CAR_01_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_01_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Ferrari_360.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 32,
        accel_from_idle_id: 7,
        max_rpm: 8222.0,
        min_rpm: 1500.0,
        aems_vol: 16000,
        ginsu_accel_vol: 23000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.500000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 1000,
    },
    EngineData {
        car_id: 2,
        main_ram_bank: "CAR_02_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_02_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Trueno_AE86.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 17,
        accel_from_idle_id: 1,
        max_rpm: 8007.0,
        min_rpm: 1250.0,
        aems_vol: 16500,
        ginsu_accel_vol: 24500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 3,
        main_ram_bank: "CAR_03_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_03_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Honda_S2000_5zigen.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 33,
        accel_from_idle_id: 0,
        max_rpm: 8311.0,
        min_rpm: 1250.0,
        aems_vol: 16000,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.100000,
        unk_float_1: 0.800000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 4,
        main_ram_bank: "CAR_04_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_04_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Honda_S2000_Spugen.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 34,
        accel_from_idle_id: 1,
        max_rpm: 8836.0,
        min_rpm: 1000.0,
        aems_vol: 16500,
        ginsu_accel_vol: 29000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 5,
        main_ram_bank: "CAR_05_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_05_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Honda_S2000_spliced.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 25,
        accel_from_idle_id: 2,
        max_rpm: 8338.0,
        min_rpm: 1000.0,
        aems_vol: 16000,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 6,
        main_ram_bank: "CAR_06_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_06_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_MitsEclipse_2000.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 21,
        accel_from_idle_id: 4,
        max_rpm: 6888.0,
        min_rpm: 1000.0,
        aems_vol: 16500,
        ginsu_accel_vol: 24500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.650000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 7,
        main_ram_bank: "CAR_07_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_07_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Nissan_300ZX_Street.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 19,
        accel_from_idle_id: 5,
        max_rpm: 7099.0,
        min_rpm: 800.0,
        aems_vol: 16500,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.650000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 8,
        main_ram_bank: "CAR_08_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_08_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Eclipse_5zigen.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 4,
        accel_from_idle_id: 6,
        max_rpm: 7145.0,
        min_rpm: 1000.0,
        aems_vol: 16500,
        ginsu_accel_vol: 24500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.700000,
        ginsu_mix_s_rpm: 0.350000,
        unk_float_1: 0.650000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 9,
        main_ram_bank: "CAR_09_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_09_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Nissan_Skyline.gin",
        use_dual_ginsu: 0,
        ginsu_decel_id: 0,
        accel_from_idle_id: 5,
        max_rpm: 8292.0,
        min_rpm: 1450.0,
        aems_vol: 14500,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.600000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 500,
    },
    EngineData {
        car_id: 10,
        main_ram_bank: "CAR_10_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_10_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Mazda_RX7.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 12,
        accel_from_idle_id: 1,
        max_rpm: 7239.0,
        min_rpm: 1100.0,
        aems_vol: 26000,
        ginsu_accel_vol: 32000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.500000,
        unk_float_2: 0.200000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 11,
        main_ram_bank: "CAR_11_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_11_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_RX8_Ramp_v1_CD.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 1,
        accel_from_idle_id: 2,
        max_rpm: 8936.0,
        min_rpm: 1250.0,
        aems_vol: 21500,
        ginsu_accel_vol: 31500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 12,
        main_ram_bank: "CAR_12_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_12_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Mustang_Drag.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 0,
        accel_from_idle_id: 6,
        max_rpm: 6509.0,
        min_rpm: 750.0,
        aems_vol: 18000,
        ginsu_accel_vol: 28000,
        accel_delta_rpm_threshold: 135.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 0.850000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.250000,
        unk_float_2: 0.750000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 13,
        main_ram_bank: "CAR_13_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_13_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Bronco_Comp.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 11,
        accel_from_idle_id: 9,
        max_rpm: 5672.0,
        min_rpm: 750.0,
        aems_vol: 18000,
        ginsu_accel_vol: 26000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.650000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 14,
        main_ram_bank: "CAR_14_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_14_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_MustSal_Ramp_V2_CD.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 29,
        accel_from_idle_id: 5,
        max_rpm: 5121.0,
        min_rpm: 750.0,
        aems_vol: 18000,
        ginsu_accel_vol: 26000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.600000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 15,
        main_ram_bank: "CAR_15_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_15_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_WRXSTi_Pull_09.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 20,
        accel_from_idle_id: 1,
        max_rpm: 6975.0,
        min_rpm: 1000.0,
        aems_vol: 22000,
        ginsu_accel_vol: 32000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 16,
        main_ram_bank: "CAR_16_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_16_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_WRX_Street.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 16,
        accel_from_idle_id: 2,
        max_rpm: 6313.0,
        min_rpm: 1000.0,
        aems_vol: 18000,
        ginsu_accel_vol: 32500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.250000,
        ginsu_mix_l_rpm: 0.800000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 17,
        main_ram_bank: "CAR_17_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_17_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_WRX_2F2F.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 2,
        accel_from_idle_id: 3,
        max_rpm: 6881.0,
        min_rpm: 1000.0,
        aems_vol: 20000,
        ginsu_accel_vol: 32000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 18,
        main_ram_bank: "CAR_18_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_18_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Nissan_240SX.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 5,
        accel_from_idle_id: 0,
        max_rpm: 7037.0,
        min_rpm: 1526.0,
        aems_vol: 18000,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 19,
        main_ram_bank: "CAR_19_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_19_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Toyota_GTS.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 18,
        accel_from_idle_id: 3,
        max_rpm: 8222.0,
        min_rpm: 1250.0,
        aems_vol: 16500,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 125.0,
        aems_mix_l_rpm: 0.300000,
        ginsu_mix_l_rpm: 0.700000,
        aems_mix_s_rpm: 0.750000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 20,
        main_ram_bank: "CAR_20_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_20_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Honda_Prelude.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 7,
        accel_from_idle_id: 3,
        max_rpm: 7158.0,
        min_rpm: 1500.0,
        aems_vol: 16000,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 21,
        main_ram_bank: "CAR_21_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_21_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_VW_Scirocco.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 26,
        accel_from_idle_id: 1,
        max_rpm: 7085.0,
        min_rpm: 1500.0,
        aems_vol: 20000,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 22,
        main_ram_bank: "CAR_22_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_22_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Honda_S2000_APEX.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 36,
        accel_from_idle_id: 1,
        max_rpm: 8284.0,
        min_rpm: 1250.0,
        aems_vol: 22500,
        ginsu_accel_vol: 30000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.400000,
        ginsu_mix_l_rpm: 0.600000,
        aems_mix_s_rpm: 0.700000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.850000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 500,
    },
    EngineData {
        car_id: 23,
        main_ram_bank: "CAR_23_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_23_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Mazda_Miata.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 10,
        accel_from_idle_id: 0,
        max_rpm: 7158.0,
        min_rpm: 1500.0,
        aems_vol: 16500,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.100000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.100000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 24,
        main_ram_bank: "CAR_24_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_24_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_VW_Drag_GTi.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 24,
        accel_from_idle_id: 3,
        max_rpm: 7363.0,
        min_rpm: 1750.0,
        aems_vol: 16000,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 25,
        main_ram_bank: "CAR_25_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_25_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_G35_350ZX_Comp_v2_AB.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 6,
        accel_from_idle_id: 4,
        max_rpm: 6599.0,
        min_rpm: 1200.0,
        aems_vol: 24000,
        ginsu_accel_vol: 28000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 26,
        main_ram_bank: "CAR_26_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_26_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_350Z_01d_shrt2.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 6,
        accel_from_idle_id: 5,
        max_rpm: 6510.0,
        min_rpm: 1200.0,
        aems_vol: 22000,
        ginsu_accel_vol: 30000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 800,
    },
    EngineData {
        car_id: 27,
        main_ram_bank: "CAR_27_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_27_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_350Z_Jason_shrt2.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 30,
        accel_from_idle_id: 7,
        max_rpm: 6596.0,
        min_rpm: 1250.0,
        aems_vol: 18000,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 1000,
    },
    EngineData {
        car_id: 28,
        main_ram_bank: "CAR_28_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_28_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_VR6_Jetta_M3.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 27,
        accel_from_idle_id: 4,
        max_rpm: 6773.0,
        min_rpm: 1000.0,
        aems_vol: 22000,
        ginsu_accel_vol: 32500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.100000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 29,
        main_ram_bank: "CAR_29_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_29_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_VW_Cabriolet.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 14,
        accel_from_idle_id: 0,
        max_rpm: 5653.0,
        min_rpm: 1350.0,
        aems_vol: 18000,
        ginsu_accel_vol: 32500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 30,
        main_ram_bank: "CAR_30_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_30_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_VR6_Jetta_M4.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 28,
        accel_from_idle_id: 5,
        max_rpm: 6548.0,
        min_rpm: 1250.0,
        aems_vol: 20000,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 31,
        main_ram_bank: "CAR_31_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_31_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_FordFocus_Road.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 35,
        accel_from_idle_id: 0,
        max_rpm: 6566.0,
        min_rpm: 1150.0,
        aems_vol: 16000,
        ginsu_accel_vol: 22000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 32,
        main_ram_bank: "CAR_32_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_32_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_FordFocus_comp2.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 8,
        accel_from_idle_id: 1,
        max_rpm: 6840.0,
        min_rpm: 1250.0,
        aems_vol: 22000,
        ginsu_accel_vol: 30000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.100000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.950000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 33,
        main_ram_bank: "CAR_33_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_33_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Protege_Ramp_V2_CD.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 23,
        accel_from_idle_id: 0,
        max_rpm: 6786.0,
        min_rpm: 1200.0,
        aems_vol: 18000,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.250000,
        ginsu_mix_l_rpm: 0.700000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.100000,
        unk_float_1: 0.750000,
        unk_float_2: 0.100000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 34,
        main_ram_bank: "CAR_34_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_34_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Protege_Ramp_Lev2_CD.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 22,
        accel_from_idle_id: 1,
        max_rpm: 7301.0,
        min_rpm: 1250.0,
        aems_vol: 18000,
        ginsu_accel_vol: 26500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 35,
        main_ram_bank: "CAR_35_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_35_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Mustang_Nscr_COMP.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 13,
        accel_from_idle_id: 7,
        max_rpm: 7421.0,
        min_rpm: 1250.0,
        aems_vol: 22000,
        ginsu_accel_vol: 32500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 36,
        main_ram_bank: "CAR_36_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_36_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Cavel_v1_Base.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 9,
        accel_from_idle_id: 1,
        max_rpm: 6508.0,
        min_rpm: 1250.0,
        aems_vol: 12500,
        ginsu_accel_vol: 28500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 1.000000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.200000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 37,
        main_ram_bank: "CAR_37_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_37_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Cavel_v1_Lev1.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 9,
        accel_from_idle_id: 3,
        max_rpm: 6958.0,
        min_rpm: 1000.0,
        aems_vol: 13500,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.250000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 38,
        main_ram_bank: "CAR_38_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_38_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Hummer.gin",
        use_dual_ginsu: 0,
        ginsu_decel_id: 11,
        accel_from_idle_id: 8,
        max_rpm: 4782.0,
        min_rpm: 1000.0,
        aems_vol: 17500,
        ginsu_accel_vol: 32500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.300000,
        ginsu_mix_l_rpm: 0.800000,
        aems_mix_s_rpm: 0.950000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.500000,
        unk_float_2: 0.600000,
        low_pass_floor_hz: 750,
    },
    EngineData {
        car_id: 39,
        main_ram_bank: "CAR_39_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_39_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Porsche_Cayenne.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 31,
        accel_from_idle_id: 8,
        max_rpm: 7052.0,
        min_rpm: 1000.0,
        aems_vol: 16500,
        ginsu_accel_vol: 28000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.250000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.950000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.750000,
        unk_float_2: 0.150000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 40,
        main_ram_bank: "CAR_40_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_40_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Acura_ITR.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 15,
        accel_from_idle_id: 1,
        max_rpm: 8326.0,
        min_rpm: 1250.0,
        aems_vol: 15000,
        ginsu_accel_vol: 24000,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.200000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.800000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.400000,
        unk_float_2: 0.300000,
        low_pass_floor_hz: 500,
    },
    EngineData {
        car_id: 14,
        main_ram_bank: "CAR_14_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_14_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_MustSal_Ramp_V2_CD.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 29,
        accel_from_idle_id: 11,
        max_rpm: 5200.0,
        min_rpm: 750.0,
        aems_vol: 18000,
        ginsu_accel_vol: 24500,
        accel_delta_rpm_threshold: 150.0,
        aems_mix_l_rpm: 0.150000,
        ginsu_mix_l_rpm: 0.950000,
        aems_mix_s_rpm: 0.900000,
        ginsu_mix_s_rpm: 0.150000,
        unk_float_1: 0.600000,
        unk_float_2: 0.250000,
        low_pass_floor_hz: 300,
    },
    EngineData {
        car_id: 12,
        main_ram_bank: "CAR_12_ENG_MB_EE.abk",
        aux_ram_bank: "CAR_12_ENG_MB_SPU.abk",
        ginsu_accel: "GIN_Mustang_Drag.gin",
        use_dual_ginsu: 1,
        ginsu_decel_id: 0,
        accel_from_idle_id: 11,
        max_rpm: 6509.0,
        min_rpm: 750.0,
        aems_vol: 16000,
        ginsu_accel_vol: 26000,
        accel_delta_rpm_threshold: 120.0,
        aems_mix_l_rpm: 0.250000,
        ginsu_mix_l_rpm: 0.900000,
        aems_mix_s_rpm: 0.850000,
        ginsu_mix_s_rpm: 0.300000,
        unk_float_1: 0.250000,
        unk_float_2: 0.750000,
        low_pass_floor_hz: 300,
    },
];

pub const DUAL_GINSU: [DualGinsu; 37] = [
    DualGinsu {
        ginsu_decel: "GIN_Mustang_Drag_DCL.gin",
        vol_low: 14000,
        vol_high: 18000,
        rpm_low: 2779,
        rpm_high: 6381,
        unknown: [
            0.250000, 0.250000, 120.000000, 0.000000, 0.200000, 0.800000, 0.700000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Mazda_RX8_DCL.gin",
        vol_low: 20000,
        vol_high: 24000,
        rpm_low: 5320,
        rpm_high: 8756,
        unknown: [
            0.030000, 0.250000, 80.000000, 0.000000, 0.250000, 0.850000, 0.700000, 0.250000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_WRX2F2F_DCL.gin",
        vol_low: 20000,
        vol_high: 22000,
        rpm_low: 4818,
        rpm_high: 6878,
        unknown: [
            0.020000, 0.250000, 150.000000, 0.000000, 0.300000, 0.700000, 0.900000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_S2000_Church_DCL.gin",
        vol_low: 10000,
        vol_high: 14500,
        rpm_low: 3692,
        rpm_high: 9182,
        unknown: [
            0.020000, 0.350000, 150.000000, 0.000000, 0.150000, 0.800000, 0.900000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Mits_5zigen_DCL.gin",
        vol_low: 12500,
        vol_high: 15000,
        rpm_low: 1826,
        rpm_high: 7097,
        unknown: [
            0.020000, 0.250000, 95.000000, 0.000000, 0.450000, 0.500000, 0.800000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_240SX_Decel.gin",
        vol_low: 14000,
        vol_high: 16500,
        rpm_low: 1120,
        rpm_high: 7012,
        unknown: [
            0.020000, 0.250000, 150.000000, 0.000000, 0.200000, 0.850000, 0.750000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Infinit_G35_DCL.gin",
        vol_low: 14000,
        vol_high: 20000,
        rpm_low: 1535,
        rpm_high: 6209,
        unknown: [
            0.200000, 0.250000, 120.000000, 0.000000, 0.200000, 0.800000, 0.850000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Honda_Prelude_DCL.gin",
        vol_low: 10000,
        vol_high: 16500,
        rpm_low: 4960,
        rpm_high: 7001,
        unknown: [
            0.020000, 0.350000, 135.000000, 0.000000, 0.250000, 0.800000, 0.850000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Ford_Focus2_DCL.gin",
        vol_low: 11000,
        vol_high: 18500,
        rpm_low: 2456,
        rpm_high: 6818,
        unknown: [
            0.020000, 0.350000, 150.000000, 0.000000, 0.350000, 0.600000, 0.750000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Cavel_DCL.gin",
        vol_low: 12000,
        vol_high: 18000,
        rpm_low: 1844,
        rpm_high: 7103,
        unknown: [
            0.020000, 0.250000, 125.000000, 0.000000, 0.600000, 0.500000, 0.800000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Mazda_Miata_DCL.gin",
        vol_low: 10000,
        vol_high: 20000,
        rpm_low: 2201,
        rpm_high: 6863,
        unknown: [
            0.020000, 0.550000, 150.000000, 0.000000, 0.150000, 0.850000, 0.750000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Bronco_DCL.gin",
        vol_low: 14000,
        vol_high: 18000,
        rpm_low: 4629,
        rpm_high: 5747,
        unknown: [
            0.020000, 0.350000, 100.000000, 0.000000, 0.350000, 0.650000, 0.750000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Mazda_RX7_DCL.gin",
        vol_low: 14500,
        vol_high: 22000,
        rpm_low: 1869,
        rpm_high: 7247,
        unknown: [
            0.030000, 0.300000, 150.000000, 0.000000, 0.400000, 0.550000, 0.850000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Nascar_DCL.gin",
        vol_low: 12500,
        vol_high: 20000,
        rpm_low: 3798,
        rpm_high: 7118,
        unknown: [
            0.050000, 0.250000, 125.000000, 0.000000, 0.150000, 0.850000, 0.750000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_VW_Cab_DCL.gin",
        vol_low: 14000,
        vol_high: 18000,
        rpm_low: 4567,
        rpm_high: 5630,
        unknown: [
            0.100000, 0.250000, 150.000000, 0.000000, 0.200000, 0.850000, 0.800000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Acura_ITR_DCL.gin",
        vol_low: 12000,
        vol_high: 20000,
        rpm_low: 2528,
        rpm_high: 8631,
        unknown: [
            0.010000, 0.250000, 120.000000, 0.000000, 0.350000, 0.650000, 0.800000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_WRX_Street_DCL.gin",
        vol_low: 16000,
        vol_high: 20000,
        rpm_low: 3916,
        rpm_high: 6339,
        unknown: [
            0.020000, 0.400000, 150.000000, 0.000000, 0.300000, 0.800000, 0.800000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Trueno_DCL.gin",
        vol_low: 10000,
        vol_high: 18500,
        rpm_low: 2019,
        rpm_high: 7532,
        unknown: [
            0.200000, 0.200000, 150.000000, 0.000000, 0.200000, 0.850000, 0.700000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Toyota_GTS_DCL.gin",
        vol_low: 12000,
        vol_high: 14000,
        rpm_low: 2099,
        rpm_high: 8077,
        unknown: [
            0.020000, 0.250000, 85.000000, 0.000000, 0.300000, 0.700000, 0.900000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_300ZX_DCL.gin",
        vol_low: 12000,
        vol_high: 18000,
        rpm_low: 1701,
        rpm_high: 7079,
        unknown: [
            0.150000, 0.400000, 80.000000, 0.000000, 0.250000, 0.850000, 0.750000, 0.250000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_WRX_STi_DCL.gin",
        vol_low: 14000,
        vol_high: 18000,
        rpm_low: 1218,
        rpm_high: 6888,
        unknown: [
            0.020000, 0.350000, 150.000000, 0.000000, 0.400000, 0.750000, 0.950000, 0.050000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Eclipse_2000_DCL.gin",
        vol_low: 11000,
        vol_high: 15000,
        rpm_low: 2502,
        rpm_high: 6829,
        unknown: [
            0.020000, 0.350000, 85.000000, 0.000000, 0.250000, 0.700000, 0.800000, 0.250000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Protege_Lev2_DCL.gin",
        vol_low: 12000,
        vol_high: 16000,
        rpm_low: 1973,
        rpm_high: 6960,
        unknown: [
            0.020000, 0.300000, 150.000000, 0.000000, 0.350000, 0.600000, 0.800000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Protege_Lev2_DCL.gin",
        vol_low: 12000,
        vol_high: 16500,
        rpm_low: 1498,
        rpm_high: 6561,
        unknown: [
            0.050000, 0.250000, 150.000000, 0.000000, 0.300000, 0.650000, 0.850000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_VW_Drag_GTi_DCL.gin",
        vol_low: 10000,
        vol_high: 13500,
        rpm_low: 2385,
        rpm_high: 7173,
        unknown: [
            0.020000, 0.400000, 125.000000, 0.000000, 0.150000, 0.700000, 0.700000, 0.150000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Honda_S2000_2f2f_DCL.gin",
        vol_low: 12000,
        vol_high: 14500,
        rpm_low: 4350,
        rpm_high: 8457,
        unknown: [
            0.010000, 0.400000, 95.000000, 0.000000, 0.200000, 0.850000, 0.900000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_VW_Scirocco_DCL.gin",
        vol_low: 15000,
        vol_high: 16500,
        rpm_low: 1831,
        rpm_high: 7115,
        unknown: [
            0.020000, 0.250000, 175.000000, 0.000000, 0.350000, 0.600000, 0.900000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_VW_Jetta_M3_DCL.gin",
        vol_low: 16000,
        vol_high: 20000,
        rpm_low: 1237,
        rpm_high: 6314,
        unknown: [
            0.200000, 0.250000, 125.000000, 0.000000, 0.250000, 0.850000, 0.850000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_VW_Jetta_M4_DCL.gin",
        vol_low: 12500,
        vol_high: 18500,
        rpm_low: 1472,
        rpm_high: 6480,
        unknown: [
            0.050000, 0.200000, 150.000000, 0.000000, 0.200000, 0.750000, 0.950000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Mustang_Saleen_DCL.gin",
        vol_low: 12500,
        vol_high: 22000,
        rpm_low: 1493,
        rpm_high: 5388,
        unknown: [
            0.020000, 0.250000, 120.000000, 0.000000, 0.350000, 0.750000, 0.750000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Nissan_350ZX_Jason_DCL.gin",
        vol_low: 12500,
        vol_high: 22000,
        rpm_low: 1560,
        rpm_high: 6415,
        unknown: [
            0.020000, 0.250000, 95.000000, 0.000000, 0.350000, 0.700000, 0.750000, 0.250000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Porsche_Cayenne_DCL.gin",
        vol_low: 12000,
        vol_high: 20000,
        rpm_low: 3842,
        rpm_high: 6060,
        unknown: [
            0.100000, 0.300000, 150.000000, 0.000000, 0.350000, 0.700000, 0.950000, 0.250000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Ferrari_360_DCL.gin",
        vol_low: 10000,
        vol_high: 14000,
        rpm_low: 2072,
        rpm_high: 8273,
        unknown: [
            0.020000, 0.300000, 150.000000, 0.000000, 0.350000, 0.500000, 0.800000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Honda_S2000_5zigen_DCL.gin",
        vol_low: 10000,
        vol_high: 18000,
        rpm_low: 1365,
        rpm_high: 8033,
        unknown: [
            0.150000, 0.300000, 150.000000, 0.000000, 0.200000, 0.750000, 0.850000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Honda_S2000_Spugen_DCL.gin",
        vol_low: 12000,
        vol_high: 16000,
        rpm_low: 2415,
        rpm_high: 8084,
        unknown: [
            0.150000, 0.300000, 150.000000, 0.000000, 0.500000, 0.500000, 0.950000, 0.100000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_Ford_Focus2_DCL.gin",
        vol_low: 12000,
        vol_high: 22000,
        rpm_low: 2456,
        rpm_high: 6818,
        unknown: [
            0.020000, 0.300000, 150.000000, 0.000000, 0.300000, 0.700000, 0.650000, 0.200000,
        ],
    },
    DualGinsu {
        ginsu_decel: "GIN_HONDA_S2000_Apex_DCL.gin",
        vol_low: 8000,
        vol_high: 18500,
        rpm_low: 2246,
        rpm_high: 7847,
        unknown: [
            0.150000, 0.300000, 150.000000, 0.000000, 0.200000, 0.800000, 0.650000, 0.300000,
        ],
    },
];

/// The 240SX's row, which is the one the runtime needs today.
pub const CAR_240SX: u32 = 18;

/// The `EngineData` row for a car id, or `None`.
///
/// Ids 12 and 14 each appear twice with a different `accel_from_idle_id`;
/// this returns the earlier row.
pub fn engine_data(car_id: u32) -> Option<&'static EngineData> {
    ENGINE_DATA.iter().find(|row| row.car_id == car_id)
}

/// The decel Ginsu a row names, resolved through [`DUAL_GINSU`].
pub fn decel_ginsu(row: &EngineData) -> Option<&'static DualGinsu> {
    if row.use_dual_ginsu == 0 {
        return None;
    }
    DUAL_GINSU.get(row.ginsu_decel_id as usize)
}

/// `0x459240`: a player car's `CarTypeInfo` index to its sound car, a
/// switch as the original's (item 54). Index 28, `LANCEREVO8`,
/// has no case and takes the default.
pub const SOUND_CAR_OF: [Option<u8>; 31] = [
    Some(22),
    Some(10),
    Some(6),
    Some(0),
    Some(19),
    Some(5),
    Some(23),
    Some(7),
    Some(14),
    Some(21),
    Some(9),
    Some(31),
    Some(28),
    Some(4),
    Some(17),
    Some(30),
    Some(12),
    Some(3),
    Some(24),
    Some(8),
    Some(32),
    Some(26),
    Some(2),
    Some(11),
    Some(1),
    Some(13),
    Some(20),
    Some(29),
    None,
    Some(25),
    Some(15),
];

/// `0x459240`'s default case, for index 28 and every traffic car.
pub const SOUND_CAR_DEFAULT: u8 = 18;

/// `0x7F2230`: each of the 33 sound cars' [`ENGINE_DATA`] row at engine
/// levels 0 to 3, the first word of each 12-byte entry. `0x4593B0` takes the
/// level from the fitted engine parts (3, 2 or 1 for parts `0x18`, `0x13`
/// or `0xF`, `0x599610`), so a stock car is level 0.
pub const ENGINE_ROWS: [[u8; 4]; 33] = [
    [18, 2, 20, 20],
    [6, 7, 8, 8],
    [25, 26, 27, 27],
    [29, 21, 24, 24],
    [22, 2, 19, 19],
    [22, 4, 5, 0],
    [18, 2, 19, 19],
    [31, 32, 36, 37],
    [6, 7, 8, 8],
    [39, 13, 41, 41],
    [31, 32, 36, 37],
    [25, 26, 27, 27],
    [29, 21, 24, 24],
    [14, 12, 12, 35],
    [38, 13, 41, 42],
    [15, 16, 17, 17],
    [4, 5, 40, 40],
    [26, 9, 27, 1],
    [22, 40, 5, 0],
    [23, 36, 37, 37],
    [14, 12, 12, 35],
    [39, 13, 41, 41],
    [23, 36, 37, 37],
    [23, 36, 37, 37],
    [4, 40, 20, 20],
    [10, 11, 11, 1],
    [10, 11, 11, 1],
    [4, 5, 0, 0],
    [33, 34, 37, 37],
    [9, 27, 1, 1],
    [26, 9, 27, 1],
    [28, 30, 7, 0],
    [28, 30, 7, 0],
];

/// `0x4593B0`: the [`ENGINE_DATA`] row a car plays, by its `CarTypeInfo`
/// index and engine level. Rows 41 and 42 repeat car ids 14 and 12, so the
/// row is an index into the table, not an id for [`engine_data`].
pub fn engine_row(car_index: u32, level: usize) -> usize {
    let sound_car = SOUND_CAR_OF
        .get(car_index as usize)
        .copied()
        .flatten()
        .unwrap_or(SOUND_CAR_DEFAULT);
    usize::from(ENGINE_ROWS[usize::from(sound_car)][level.min(3)])
}

/// The row [`engine_row`] names.
pub fn engine_data_at(row: usize) -> Option<&'static EngineData> {
    ENGINE_DATA.get(row)
}

#[cfg(test)]
mod sound_map_tests {
    use super::*;

    /// The executable's map puts each car on its own engine: the 240SX
    /// (index 3) on row 18, the Miata (4) on row 23, its own
    /// `GIN_Mazda_Miata.gin`, and index 28 through the default onto row 22.
    #[test]
    fn the_sound_map_gives_each_car_its_row() {
        assert_eq!(engine_row(3, 0), 18);
        assert_eq!(engine_row(3, 0), CAR_240SX as usize);
        assert_eq!(engine_row(4, 0), 23);
        assert_eq!(
            engine_data_at(engine_row(4, 0)).map(|row| row.ginsu_accel),
            Some("GIN_Mazda_Miata.gin")
        );
        assert_eq!(engine_row(28, 0), 22);
        assert_eq!(engine_row(27, 0), 9, "the Skyline");
        assert_eq!(
            engine_data_at(engine_row(27, 0)).map(|row| row.ginsu_accel),
            Some("GIN_Nissan_Skyline.gin")
        );
        // Every row a stock car can name exists, and its id is its index.
        for index in 0..SOUND_CAR_OF.len() as u32 {
            let row = engine_row(index, 0);
            let data = engine_data_at(row).expect("row exists");
            assert_eq!(data.car_id as usize, row, "car {index}");
        }
        // Every level's row exists too.
        assert!(ENGINE_ROWS
            .iter()
            .flatten()
            .all(|&row| engine_data_at(usize::from(row)).is_some()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 240SX resolves to the two files that carry its engine.
    #[test]
    fn the_240sx_row_resolves_to_its_own_files() {
        let row = engine_data(CAR_240SX).expect("car 18 exists");
        assert_eq!(row.main_ram_bank, "CAR_18_ENG_MB_EE.abk");
        assert_eq!(row.aux_ram_bank, "CAR_18_ENG_MB_SPU.abk");
        assert_eq!(row.ginsu_accel, "GIN_Nissan_240SX.gin");
        let decel = decel_ginsu(row).expect("the 240SX uses a dual ginsu");
        assert_eq!(decel.ginsu_decel, "GIN_240SX_Decel.gin");
        // The table's bounds are that file's own header, rounded down.
        assert_eq!((decel.rpm_low, decel.rpm_high), (1120, 7012));
    }

    /// Car 12 against an outside transcription, field for field. If the
    /// struct stride or field order were wrong this could not hold.
    #[test]
    fn car_twelve_matches_the_published_transcription() {
        let row = engine_data(12).expect("car 12 exists");
        assert_eq!(row.main_ram_bank, "CAR_12_ENG_MB_EE.abk");
        assert_eq!(row.aux_ram_bank, "CAR_12_ENG_MB_SPU.abk");
        assert_eq!(row.ginsu_accel, "GIN_Mustang_Drag.gin");
        assert_eq!(row.use_dual_ginsu, 1);
        assert_eq!(row.ginsu_decel_id, 0);
        assert_eq!(row.accel_from_idle_id, 6);
        assert_eq!(row.max_rpm, 6509.0);
        assert_eq!(row.min_rpm, 750.0);
        assert_eq!(row.aems_vol, 18000);
        assert_eq!(row.ginsu_accel_vol, 28000);
        assert_eq!(row.accel_delta_rpm_threshold, 135.0);
    }

    fn tables() -> Ginsu {
        Ginsu {
            rpm_low: 1000.0,
            rpm_high: 3000.0,
            rate: 36_000,
            samples: vec![0; 450],
            bounds: vec![0, 100, 250, 450],
            rpm_positions: vec![0, 100, 300],
        }
    }

    /// `0x466840` reads the rpm through the first table and clamps at its
    /// ends.
    #[test]
    fn the_rpm_table_places_an_engine_speed_in_the_recording() {
        let ginsu = tables();
        assert_eq!(ginsu.position_for_rpm(500.0), 0);
        assert_eq!(ginsu.position_for_rpm(1000.0), 0);
        assert_eq!(ginsu.position_for_rpm(1500.0), 50);
        assert_eq!(ginsu.position_for_rpm(2000.0), 100);
        assert_eq!(ginsu.position_for_rpm(2500.0), 200);
        assert_eq!(ginsu.position_for_rpm(3000.0), 300);
        assert_eq!(ginsu.position_for_rpm(9000.0), 300);
    }

    /// A position and its fractional grain are each other's inverse.
    #[test]
    fn a_position_and_its_grain_round_trip() {
        let ginsu = tables();
        assert_eq!(ginsu.grain_at(0), 0.0);
        assert_eq!(ginsu.grain_at(50), 0.5);
        assert_eq!(ginsu.grain_at(175), 1.5);
        assert_eq!(ginsu.grain_at(450), 3.0);
        assert_eq!(ginsu.grain_at(9_999), 3.0);
        for position in [0i64, 17, 100, 199, 250, 333, 449] {
            let back = ginsu.position_of_grain(ginsu.grain_at(position));
            assert!(
                (back - position).abs() <= 1,
                "{position} came back as {back}"
            );
        }
    }

    /// `0x4669D0`'s length runs smoothly from grain to grain rather than
    /// stepping at each boundary.
    #[test]
    fn the_grain_length_is_smoothed_across_neighbours() {
        let ginsu = tables();
        // Grain 0 is 100, grain 1 is 150, grain 2 is 200.
        assert_eq!(ginsu.grain_length_at(0.0), 100.0);
        // At a boundary it is the mean of the grains either side.
        assert_eq!(ginsu.grain_length_at(1.0), 125.0);
        assert_eq!(ginsu.grain_length_at(3.0), 200.0);
        let a = ginsu.grain_length_at(0.99);
        let b = ginsu.grain_length_at(1.01);
        assert!(
            (a - b).abs() < 5.0,
            "a step of {} across a boundary",
            (a - b).abs()
        );
    }

    /// Every row names plausible files, every rev range is an engine's, and
    /// every decel id resolves.
    #[test]
    fn every_row_is_internally_consistent() {
        for row in ENGINE_DATA.iter() {
            assert!(row.main_ram_bank.ends_with(".abk"));
            assert!(row.aux_ram_bank.ends_with(".abk"));
            assert!(row.ginsu_accel.ends_with(".gin"));
            assert!(row.max_rpm > row.min_rpm, "car {}", row.car_id);
            assert!(
                (4000.0..10000.0).contains(&row.max_rpm),
                "car {} max_rpm {}",
                row.car_id,
                row.max_rpm,
            );
            if row.use_dual_ginsu != 0 {
                assert!(
                    decel_ginsu(row).is_some(),
                    "car {} decel id {} does not resolve",
                    row.car_id,
                    row.ginsu_decel_id,
                );
            }
        }
        for row in DUAL_GINSU.iter() {
            assert!(row.ginsu_decel.ends_with(".gin"));
            assert!(row.rpm_low < row.rpm_high);
        }
    }
}

// ---------------------------------------------------------------------
// GINSU DECODE
//
// Decoded against the published format rather than inferred: the container
// is vgmstream's `meta_GIN` and the payload is its `coding_EA_XAS_V0`. The
// v49 guess here was EA ADPCM r3 framed on the second table's entries read
// as byte offsets, and it was wrong three ways at once - wrong codec, wrong
// payload start, and a table that holds sample indices rather than bytes.
//
// The field map, every entry of which the shipped files agree with:
//
// ```text
//   0x00  "Gnsu"                    magic ("Octn" in 2013+ titles)
//   0x04  "20\0\0"                  version
//   0x08  f32 rpm_low               matches DUAL_GINSU's own bounds
//   0x0C  f32 rpm_high
//   0x10  u32 rpm-up table entries  50 in every shipped ginsu
//   0x14  u32 rpm table entries     166 for the 240SX
//   0x18  u32 total samples         167,298
//   0x1C  u32 sample rate           36,000
//   0x20  u32[0x10 + 1]             rpm-up table, sample indices
//         u32[0x14 + 1]             rpm table, grain boundaries
//         EA-XAS v0                 0x13 bytes per 32 samples, mono
// ```
//
// So the payload starts at `0x20 + (a + 1) * 4 + (b + 1) * 4`, which is 904
// for the 240SX, and 904 + ceil(167298 / 32) * 0x13 is 100,255, the file
// size to the byte. v49 started the payload at a hardcoded 640, which is 66
// entries inside the second table.
//
// **The second table is the rpm map, and it is why no lamp of authoring is
// needed here.** Its 167 ascending sample indices bound 166 grains, and a
// grain is one four-stroke cycle: grain 0 runs 2,879 samples, which at
// 36 kHz is 0.0800 s, which is two crank revolutions at 1,500 rpm against
// the header's own `rpm_low` of 1,526. The last grain gives 7,047 against a
// `rpm_high` of 7,037. Every grain's engine speed therefore falls out of its
// own length, and playback needs no pitch guess at all.
// ---------------------------------------------------------------------

/// Where the two tables begin, after the eight header words.
const GINSU_TABLES: usize = 0x20;
/// Bytes per EA-XAS v0 frame: two history samples packed with the shift and
/// the coefficient index, then fifteen bytes of nibble pairs.
const XAS_FRAME_BYTES: usize = 0x13;
/// And the samples one frame carries: the two from the header and thirty
/// nibbles.
const XAS_FRAME_SAMPLES: usize = 32;

/// Standard CD-XA K0/K1 filter pairs, which EA-XAS uses unchanged. Only four
/// pairs exist; a header naming a higher index decodes with zeroes, which is
/// what the reference decoder does rather than rejecting the frame.
const XA_COEFS: [(f32, f32); 16] = [
    (0.0, 0.0),
    (0.9375, 0.0),
    (1.796875, -0.8125),
    (1.53125, -0.859375),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
    (0.0, 0.0),
];

/// A four-stroke engine fires once per two crank revolutions, so a cycle per
/// second is sixty rpm halved again.
const RPM_PER_CYCLE_HZ: f32 = 120.0;

/// A parsed Ginsu: the header, the PCM it decodes to, and the grain map.
pub struct Ginsu {
    pub rpm_low: f32,
    pub rpm_high: f32,
    pub rate: u32,
    pub samples: Vec<i16>,
    /// Sample index of each grain boundary, so grain `i` spans
    /// `bounds[i]..bounds[i + 1]`. One longer than the grain count.
    pub bounds: Vec<u32>,
    /// The first table: a sample position for each of `rpm_low` to
    /// `rpm_high` in even steps, fifty steps in every shipped file. It is
    /// how the original finds where in the recording an engine speed is
    /// ([`Ginsu::position_for_rpm`]), and it runs backwards in the decel
    /// files, whose sweep does.
    pub rpm_positions: Vec<u32>,
}

impl Ginsu {
    pub fn grains(&self) -> usize {
        self.bounds.len().saturating_sub(1)
    }

    /// `0x466840`: the sample position the recording was at when the engine
    /// turned `rpm`, read through [`Ginsu::rpm_positions`]. The first entry
    /// at and below `rpm_low`, the last at and above `rpm_high`.
    pub fn position_for_rpm(&self, rpm: f32) -> i64 {
        let table = &self.rpm_positions;
        let steps = table.len().saturating_sub(1);
        let Some(&first) = table.first() else {
            return 0;
        };
        if steps == 0 || rpm <= self.rpm_low {
            return i64::from(first);
        }
        if rpm >= self.rpm_high {
            return i64::from(table[steps]);
        }
        let at = (rpm - self.rpm_low) * steps as f32 / (self.rpm_high - self.rpm_low);
        let index = (at.floor().max(0.0) as usize).min(steps - 1);
        let (from, to) = (table[index] as f32, table[index + 1] as f32);
        (from + (at - index as f32) * (to - from)).round() as i64
    }

    /// `0x466AF0`: the grain `position` falls in, and how far through it,
    /// as one number. 0 at and before the first boundary, the grain count at
    /// and past the last.
    pub fn grain_at(&self, position: i64) -> f32 {
        let count = self.grains();
        if count == 0 || position <= i64::from(self.bounds[0]) {
            return 0.0;
        }
        if position >= i64::from(self.bounds[count]) {
            return count as f32;
        }
        let index = self
            .bounds
            .partition_point(|&bound| i64::from(bound) <= position)
            .saturating_sub(1)
            .min(count - 1);
        let (from, to) = (self.bounds[index] as f32, self.bounds[index + 1] as f32);
        index as f32 + (position as f32 - from) / (to - from).max(1.0)
    }

    /// `0x466910`: the sample position a fractional grain stands for, the
    /// inverse of [`Ginsu::grain_at`].
    pub fn position_of_grain(&self, grain: f32) -> i64 {
        let count = self.grains();
        if count == 0 {
            return 0;
        }
        if grain <= 0.0 {
            return i64::from(self.bounds[0]);
        }
        if grain >= count as f32 {
            return i64::from(self.bounds[count]);
        }
        let index = (grain.floor() as usize).min(count - 1);
        let (from, to) = (self.bounds[index] as f32, self.bounds[index + 1] as f32);
        (from + (grain - index as f32) * (to - from)).round() as i64
    }

    /// `0x4669D0`: how many samples a grain runs at a fractional index,
    /// averaged across its neighbours so that it moves smoothly from one
    /// grain to the next. The player measures drift in grains with it.
    pub fn grain_length_at(&self, grain: f32) -> f32 {
        let count = self.grains();
        if count == 0 {
            return 0.0;
        }
        let bound = |index: usize| self.bounds[index.min(count)] as f32;
        if count < 3 {
            let index = (grain.max(0.0) as usize).min(count - 1);
            return bound(index + 1) - bound(index);
        }
        let mut grain = grain;
        let mut index = grain.floor() as i64;
        let (start, end);
        if index < 1 {
            if index < 0 {
                grain = 0.0;
                index = 0;
            }
            start = bound(1) - bound(0);
            end = (bound(2) - bound(0)) * 0.5;
        } else if (index as usize) < count - 1 {
            let at = index as usize;
            start = (bound(at + 1) - bound(at - 1)) * 0.5;
            end = (bound(at + 2) - bound(at)) * 0.5;
        } else {
            if index as usize >= count {
                grain = count as f32;
                index = count as i64 - 1;
            }
            start = (bound(count) - bound(count - 2)) * 0.5;
            end = bound(count) - bound(count - 1);
        }
        (end - start) * (grain - index as f32) + start
    }

    /// The engine speed grain `i` was captured at, from its own length.
    ///
    /// Derived, not authored: the grain is one cycle, so its duration is the
    /// cycle time and the rpm follows. Agrees with the header's `rpm_low`
    /// and `rpm_high` at both ends of every shipped file.
    pub fn grain_rpm(&self, index: usize) -> f32 {
        let (Some(&from), Some(&to)) = (self.bounds.get(index), self.bounds.get(index + 1)) else {
            return self.rpm_low;
        };
        let length = to.saturating_sub(from).max(1) as f32;
        RPM_PER_CYCLE_HZ * self.rate as f32 / length
    }

    /// Whether the grains run from idle upwards.
    ///
    /// The accel ginsus do; the decel ones are the same sweep recorded on
    /// the way back down, so their table descends. `GIN_240SX_Decel` reads
    /// 7,042 to 1,112 against a header saying 1,121 to 7,012 - the same
    /// range, backwards - and every one of the 37 `_DCL` and `_Decel` files
    /// behaves the same way.
    pub fn ascending(&self) -> bool {
        let count = self.grains();
        count < 2 || self.grain_rpm(count - 1) >= self.grain_rpm(0)
    }

    /// The grain captured closest to `rpm`.
    ///
    /// Monotone in rpm either way round, so this is a bisection; it is
    /// written as one because the audio thread runs it per buffer.
    pub fn grain_for_rpm(&self, rpm: f32) -> usize {
        let count = self.grains();
        if count == 0 {
            return 0;
        }
        let up = self.ascending();
        let (mut low, mut high) = (0usize, count - 1);
        while low < high {
            let mid = (low + high) / 2;
            let before = if up {
                self.grain_rpm(mid) < rpm
            } else {
                self.grain_rpm(mid) > rpm
            };
            if before {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        // Bisection lands on the first grain at or past `rpm`; the one before
        // it may be nearer.
        if low > 0 {
            let at = self.grain_rpm(low);
            let previous = self.grain_rpm(low - 1);
            if (rpm - previous).abs() <= (at - rpm).abs() {
                return low - 1;
            }
        }
        low
    }
}

fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn f32at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Decodes one EA-XAS v0 frame, appending its 32 samples to `out`.
///
/// The frame header is one little-endian word: the coefficient index in its
/// low nibble, the shift in the low nibble of its high half, and the two
/// seed samples in the top twelve bits of each half. Then fifteen bytes of
/// nibble pairs, high nibble first.
fn decode_xas_v0(frame: &[u8], out: &mut Vec<i16>) {
    let header = u32at(frame, 0);
    let (coef1, coef2) = XA_COEFS[(header & 0x0F) as usize];
    let mut hist2 = ((header & 0xFFF0) as u16) as i16 as f32;
    let mut hist1 = (((header >> 16) & 0xFFF0) as u16) as i16 as f32;
    let shift = ((header >> 16) & 0x0F) as i32;
    out.push(hist2 as i16);
    out.push(hist1 as i16);
    for i in 0..30usize {
        let byte = frame[4 + i / 2];
        let nibble = if i & 1 == 1 { byte & 0x0F } else { byte >> 4 } as u32;
        // Sign-extend the nibble into the top of a 16-bit word, then scale.
        let delta = ((((nibble << 12) as u16) as i16) as i32 >> shift) as f32;
        let sample = (delta + hist1 * coef1 + hist2 * coef2).clamp(-32768.0, 32767.0);
        out.push(sample as i16);
        hist2 = hist1;
        hist1 = sample;
    }
}

/// Parses a `.gin` and decodes its payload into one PCM16 buffer.
///
/// Returns `None` when the magic, the header or the payload length disagree
/// with the format. The length check is worth having: the frame count the
/// header implies matches the file size to the byte in all 84 shipped
/// ginsus, so a file that misses it is not one of these.
pub fn decode_ginsu(bytes: &[u8]) -> Option<Ginsu> {
    if bytes.len() < GINSU_TABLES || &bytes[..4] != b"Gnsu" {
        return None;
    }
    let rpm_up_entries = u32at(bytes, 0x10) as usize;
    let rpm_entries = u32at(bytes, 0x14) as usize;
    let total = u32at(bytes, 0x18) as usize;
    let rate = u32at(bytes, 0x1C);
    if total == 0 || rate == 0 || rpm_entries == 0 {
        return None;
    }

    let rpm_table = GINSU_TABLES.checked_add(rpm_up_entries.checked_add(1)?.checked_mul(4)?)?;
    let start = rpm_table.checked_add(rpm_entries.checked_add(1)?.checked_mul(4)?)?;
    if start > bytes.len() {
        return None;
    }

    let bounds = (0..=rpm_entries)
        .map(|i| u32at(bytes, rpm_table + i * 4))
        .collect::<Vec<_>>();
    let rpm_positions = (0..=rpm_up_entries)
        .map(|i| u32at(bytes, GINSU_TABLES + i * 4))
        .collect::<Vec<_>>();

    let frames = total.div_ceil(XAS_FRAME_SAMPLES);
    if bytes.len() - start < frames * XAS_FRAME_BYTES {
        return None;
    }
    let mut samples = Vec::with_capacity(frames * XAS_FRAME_SAMPLES);
    for frame in 0..frames {
        let at = start + frame * XAS_FRAME_BYTES;
        decode_xas_v0(&bytes[at..at + XAS_FRAME_BYTES], &mut samples);
    }
    samples.truncate(total);

    Some(Ginsu {
        rpm_low: f32at(bytes, 8),
        rpm_high: f32at(bytes, 12),
        rate,
        samples,
        bounds,
        rpm_positions,
    })
}
