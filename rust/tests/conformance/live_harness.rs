//! Reusable public harness for local hidden-window `Overwatch.exe` (104319) L3
//! verification and pure-data Golden Trace export / offline CI replay.
//!
//! All live-client tests depend on a local retail `Overwatch.exe` install and
//! MUST carry `#[ignore]` so GitHub Actions CI never launches a game client.
//! Developers without a local client still get hard regression coverage through
//! `fixtures/conformance/golden_traces/*.json` via `replay_golden_trace`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[allow(unused_imports)]
pub use crate::l3_client::{
    L3DuelSession as LiveDuelSession, L3Result as LiveProbeResult,
    L3SoloSession as LiveSoloSession, case_enabled, has_case_filter,
};
use crate::p5_calibration::{
    O4CalibrationResult, P5SamplerProfile, P5TapeSample, compare_o4_trajectory,
};

/// Pure-data snapshot of a verified client-vs-server trajectory (no copyright
/// assets, no binary dumps, only numeric ticks, `[x, y, z]` coordinates, and
/// strict O4 thresholds).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GoldenClientTrace {
    pub schema_version: u32,
    pub case_id: String,
    pub hero: String,
    pub mechanic: String,
    pub build: u32,
    pub inputs: Vec<String>,
    pub max_mean_err_cm: f64,
    pub max_peak_err_cm: f64,
    pub lag_ticks: i32,
    pub server_samples: Vec<P5TapeSample>,
    pub samples: Vec<P5TapeSample>,
}

pub fn golden_traces_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("conformance")
        .join("golden_traces")
}

/// Optional export hook: when `ORPHEUS_EXPORT_GOLDEN_TRACE_DIR` is set, writes
/// a compact pure-data JSON trace file suitable for committing into CI.
pub fn export_golden_trace(trace: &GoldenClientTrace) -> Result<Option<PathBuf>, String> {
    let Some(dir) = std::env::var_os("ORPHEUS_EXPORT_GOLDEN_TRACE_DIR") else {
        return Ok(None);
    };
    let dir = PathBuf::from(dir);
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let slug = trace.case_id.to_ascii_lowercase().replace(['-', ' '], "_");
    let path = dir.join(format!("{slug}.json"));
    let mut json = serde_json::to_string_pretty(trace)
        .map_err(|e| format!("serialize golden trace {}: {e}", trace.case_id))?;
    json.push('\n');
    fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(Some(path))
}

pub fn load_golden_trace(path: &Path) -> Result<GoldenClientTrace, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

pub fn load_all_golden_traces() -> Result<Vec<(PathBuf, GoldenClientTrace)>, String> {
    let dir = golden_traces_dir();
    let entries = fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no golden traces found in {}", dir.display()));
    }
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let trace = load_golden_trace(&path)?;
        out.push((path, trace));
    }
    Ok(out)
}

/// Replays a pure-data Golden Trace through the exact same O4 centimeter
/// comparator used by live `Overwatch.exe` calibration sessions.
pub fn replay_golden_trace(trace: &GoldenClientTrace) -> Result<O4CalibrationResult, String> {
    if trace.schema_version != 1 {
        return Err(format!(
            "{}: unsupported schema_version {}",
            trace.case_id, trace.schema_version
        ));
    }
    if trace.samples.len() < 15 || trace.server_samples.len() < 15 {
        return Err(format!(
            "{}: golden trace requires >= 15 matched samples (client={}, server={})",
            trace.case_id,
            trace.samples.len(),
            trace.server_samples.len()
        ));
    }
    let synthetic_verified = P5SamplerProfile {
        schema_version: 1,
        build: trace.build,
        calibration_status: "verified".to_owned(),
        sample_hz: 62,
        pe_time_date_stamp: Some(1),
        pe_size_of_image: Some(1),
        g2_pos_chain: Some(crate::p5_calibration::PointerChainSpec {
            base_rva: 0x1,
            offsets: vec![0x0],
        }),
        g2_vel_chain: None,
        g3_reticle_chain: None,
        notes: format!("offline golden trace replay for {}", trace.case_id),
    };
    let shifted_client: Vec<P5TapeSample> = trace
        .samples
        .iter()
        .map(|s| P5TapeSample {
            tick: (i64::from(s.tick) + i64::from(trace.lag_ticks)).max(0) as u32,
            ..*s
        })
        .collect();
    let res = compare_o4_trajectory(&shifted_client, &trace.server_samples, &synthetic_verified);
    if res.matched_samples < 15 {
        return Err(format!(
            "{}: matched_samples={} < 15",
            trace.case_id, res.matched_samples
        ));
    }
    if res.mean_err_cm > trace.max_mean_err_cm || res.max_err_cm > trace.max_peak_err_cm {
        return Err(format!(
            "{}: O4 threshold exceeded: mean={:.2}cm (limit {:.2}cm) max={:.2}cm (limit {:.2}cm)",
            trace.case_id,
            res.mean_err_cm,
            trace.max_mean_err_cm,
            res.max_err_cm,
            trace.max_peak_err_cm
        ));
    }
    Ok(res)
}
