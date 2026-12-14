use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::adapters::ServerKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Pass,
    Partial,
    Fail,
    Unsupported,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Partial => "PARTIAL",
            Self::Fail => "FAIL",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CaseOutcome {
    pub id: String,
    pub tier: String,
    pub category: String,
    pub verdict: Verdict,
    pub evidence: String,
}

#[derive(Clone, Debug)]
pub struct ServerSuiteResult {
    pub server: ServerKind,
    pub outcomes: Vec<CaseOutcome>,
    pub startup_error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ThreeWayReport {
    pub generated_at: String,
    pub results: Vec<ServerSuiteResult>,
}

pub fn report_output_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ORPHEUS_CONFORMANCE_REPORT") {
        return PathBuf::from(p);
    }
    PathBuf::from(
        r"C:\Users\dongl\.gemini\antigravity\brain\e45f5f04-724e-40e6-8070-9f3acfb3359b\CONFORMANCE_3WAY_REPORT.md",
    )
}

pub fn write_report(report: &ThreeWayReport) -> Result<PathBuf, String> {
    let path = report_output_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create report dir: {e}"))?;
    }
    let md = render_markdown(report);
    fs::write(&path, md).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}

pub fn render_markdown(report: &ThreeWayReport) -> String {
    let mut out = String::new();
    out.push_str("# ORPHEUS 3-Way Behavioral Conformance Report\n\n");
    out.push_str(&format!("Generated: `{}`\n\n", report.generated_at));

    out.push_str("## Summary Matrix\n\n");
    out.push_str("| Server | PASS | PARTIAL | FAIL | UNSUPPORTED | Startup |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: | --- |\n");
    for res in &report.results {
        let mut pass = 0usize;
        let mut partial = 0usize;
        let mut fail = 0usize;
        let mut unsup = 0usize;
        for o in &res.outcomes {
            match o.verdict {
                Verdict::Pass => pass += 1,
                Verdict::Partial => partial += 1,
                Verdict::Fail => fail += 1,
                Verdict::Unsupported => unsup += 1,
            }
        }
        let startup = if res.startup_error.is_some() {
            "ERROR"
        } else {
            "OK"
        };
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            res.server.display_name(),
            pass,
            partial,
            fail,
            unsup,
            startup
        ));
    }
    out.push('\n');

    for res in &report.results {
        if let Some(err) = &res.startup_error {
            out.push_str(&format!(
                "### {} Startup Error\n\n```\n{}\n```\n\n",
                res.server.display_name(),
                err
            ));
        }
    }

    type RowKey = (String, String, String);
    type RowEntries = Vec<(ServerKind, Verdict, String)>;
    let mut rows: BTreeMap<RowKey, RowEntries> = BTreeMap::new();
    for res in &report.results {
        for o in &res.outcomes {
            rows.entry((o.tier.clone(), o.category.clone(), o.id.clone()))
                .or_default()
                .push((res.server, o.verdict, o.evidence.clone()));
        }
    }

    out.push_str("## Side-by-Side Case Matrix\n\n");
    out.push_str("| Tier | Category | Case ID | Current Rust | Memcpy Rust | Python ZXYM12.11 | Evidence |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
    for ((tier, cat, id), entries) in &rows {
        let find = |kind: ServerKind| -> (&str, String) {
            entries
                .iter()
                .find(|(k, _, _)| *k == kind)
                .map(|(_, v, e)| (v.label(), e.replace('|', "/").replace('\n', " ")))
                .unwrap_or(("-", String::new()))
        };
        let (v1, e1) = find(ServerKind::CurrentRust);
        let (v2, e2) = find(ServerKind::MemcpyRust);
        let (v3, e3) = find(ServerKind::PythonZxym);
        let merged_ev = format!("CR:[{e1}] MC:[{e2}] PY:[{e3}]");
        out.push_str(&format!(
            "| `{tier}` | `{cat}` | `{id}` | **{v1}** | **{v2}** | **{v3}** | {merged_ev} |\n"
        ));
    }

    out
}

pub fn sample_report_for_unit_test() -> ThreeWayReport {
    ThreeWayReport {
        generated_at: "unit-test".to_owned(),
        results: vec![
            ServerSuiteResult {
                server: ServerKind::CurrentRust,
                outcomes: vec![CaseOutcome {
                    id: "pr_bot_headshot_zone_vs_bodyshot".to_owned(),
                    tier: "tier4_core_world".to_owned(),
                    category: "pr_bot".to_owned(),
                    verdict: Verdict::Pass,
                    evidence: "body=70 crit=false; head=140 crit=true".to_owned(),
                }],
                startup_error: None,
            },
            ServerSuiteResult {
                server: ServerKind::MemcpyRust,
                outcomes: vec![CaseOutcome {
                    id: "pr_bot_headshot_zone_vs_bodyshot".to_owned(),
                    tier: "tier4_core_world".to_owned(),
                    category: "pr_bot".to_owned(),
                    verdict: Verdict::Partial,
                    evidence: "crit ok, voice missing".to_owned(),
                }],
                startup_error: None,
            },
            ServerSuiteResult {
                server: ServerKind::PythonZxym,
                outcomes: vec![CaseOutcome {
                    id: "pr_bot_headshot_zone_vs_bodyshot".to_owned(),
                    tier: "tier4_core_world".to_owned(),
                    category: "pr_bot".to_owned(),
                    verdict: Verdict::Pass,
                    evidence: "body=70 crit=false; head=140 crit=true".to_owned(),
                }],
                startup_error: None,
            },
        ],
    }
}
