#![forbid(unsafe_code)]
#![allow(dead_code)]

#[path = "conformance/adapters.rs"]
mod adapters;
#[path = "conformance/probes.rs"]
mod probes;
#[path = "conformance/report.rs"]
mod report;
#[path = "conformance/runner.rs"]
mod runner;
#[path = "conformance/schema.rs"]
mod schema;
#[path = "conformance/wire_client.rs"]
mod wire_client;

#[test]
fn conformance_corpora_parse_and_cover_all_32_heroes() {
    let corpora = schema::load_all_corpora().expect("conformance corpora should load");
    schema::validate_corpora(&corpora).expect("conformance corpora should validate cleanly");
}

#[test]
fn conformance_corpora_cover_all_mandatory_full_game_mechanics() {
    let corpora = schema::load_all_corpora().expect("conformance corpora should load");
    schema::validate_mandatory_mechanics(&corpora)
        .expect("conformance corpora should cover all requested full-game behaviors");
}

#[test]
fn conformance_report_renderer_produces_valid_markdown() {
    let sample = report::sample_report_for_unit_test();
    let md = report::render_markdown(&sample);
    assert!(md.contains("ORPHEUS 3-Way Behavioral Conformance Report"));
    assert!(md.contains("Current Rust"));
    assert!(md.contains("Memcpy Rust"));
    assert!(md.contains("Python ZXYM12.11"));
    assert!(md.contains("pr_bot_headshot_zone_vs_bodyshot"));
}

#[test]
#[ignore = "requires 104319 runtime and target servers"]
fn live_three_way_conformance() {
    runner::run_live_three_way().expect("live 3-way conformance suite failed");
}
