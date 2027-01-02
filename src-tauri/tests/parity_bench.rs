//! Release parity tests against recorded pre-optimization goldens.
//!
//! Run in release:
//!   cargo test --release --test parity_bench -- --nocapture
//! Print golden values again:
//!   cargo test --release --test parity_bench capture_goldens -- --ignored --nocapture
//! Optional strict confidence bits:
//!   MIMIC_PARITY_STRICT_BITS=1 cargo test --release --test parity_bench -- --nocapture

mod common;

use common::{Golden, build_cases};

/// Recorded pre-optimization results (release build, Rust 2024, Windows).
const GOLDENS: &[Golden] = &[
    Golden {
        case: "small_region_gray_native",
        result: Some(([140, 90], 1.0)),
    },
    Golden {
        case: "small_region_gray_multi",
        result: Some(([140, 90], 1.0)),
    },
    Golden {
        case: "small_region_color_native",
        result: Some(([140, 90], 1.0)),
    },
    Golden {
        case: "small_region_color_multi",
        result: Some(([140, 90], 1.0)),
    },
    Golden {
        case: "target_window_gray_native",
        result: Some(([200, 140], 1.0)),
    },
    Golden {
        case: "target_window_gray_multi",
        result: Some(([200, 140], 1.0)),
    },
    Golden {
        case: "target_window_color_native",
        result: Some(([200, 140], 1.0)),
    },
    Golden {
        case: "target_window_color_multi",
        result: Some(([200, 140], 1.0)),
    },
    Golden {
        case: "full_monitor_gray_native",
        result: Some(([512, 384], 1.0)),
    },
    Golden {
        case: "full_monitor_gray_multi",
        result: Some(([512, 384], 1.0)),
    },
    Golden {
        case: "full_monitor_color_native",
        result: Some(([512, 384], 1.0)),
    },
    Golden {
        case: "full_monitor_color_multi",
        result: Some(([512, 384], 1.0)),
    },
    Golden {
        case: "scale_90_gray_multi",
        result: Some(([126, 81], 0.9637778796800067)),
    },
    Golden {
        case: "scale_90_color_multi",
        result: Some(([126, 81], 0.9615506794106368)),
    },
    Golden {
        case: "scale_110_gray_multi",
        result: Some(([154, 99], 0.9722490740220358)),
    },
    Golden {
        case: "scale_110_color_multi",
        result: Some(([154, 99], 0.9710368090578441)),
    },
    Golden {
        case: "no_match_gray_native",
        result: None,
    },
    Golden {
        case: "no_match_color_multi",
        result: None,
    },
];

fn golden_for(name: &str) -> Option<Golden> {
    GOLDENS.iter().find(|golden| golden.case == name).copied()
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-only parity test; run with cargo test --release"
)]
fn parity_matches_pre_optimization_goldens() {
    let cases = build_cases();
    assert_eq!(
        cases.len(),
        GOLDENS.len(),
        "golden table must contain one entry per case"
    );
    let print_goldens = std::env::var_os("MIMIC_PRINT_GOLDENS").is_some();
    let strict_bits = std::env::var_os("MIMIC_PARITY_STRICT_BITS").is_some();
    let mut bit_identical = 0usize;
    let mut tolerance_only = 0usize;
    let mut no_match_count = 0usize;

    for case in &cases {
        let actual = case.run();
        let golden = golden_for(&case.name)
            .unwrap_or_else(|| panic!("missing golden entry for case '{}'", case.name));
        match (actual, golden.result) {
            (Some((score, pos)), Some((golden_pos, golden_score))) => {
                assert_eq!(
                    pos, golden_pos,
                    "coordinate mismatch for case '{}'",
                    case.name
                );
                let bits_match = score.to_bits() == golden_score.to_bits();
                let delta = (score - golden_score).abs();
                if bits_match {
                    bit_identical += 1;
                } else {
                    tolerance_only += 1;
                }
                if strict_bits {
                    assert_eq!(
                        score.to_bits(),
                        golden_score.to_bits(),
                        "confidence bits differ for case '{}': actual={score:?} golden={golden_score:?}",
                        case.name
                    );
                } else {
                    assert!(
                        delta <= 1e-9,
                        "confidence differs for case '{}' by {delta:e} (actual={score:?}, golden={golden_score:?})",
                        case.name
                    );
                }
                if print_goldens {
                    println!(
                        "{:<28} {:<12} pos={:?} score={:?} bits=0x{:016x} delta={:e} bits_match={}",
                        case.name,
                        case.mode,
                        pos,
                        score,
                        score.to_bits(),
                        delta,
                        bits_match
                    );
                }
            }
            (None, None) => {
                no_match_count += 1;
                if print_goldens {
                    println!("{:<28} {:<12} no-match", case.name, case.mode);
                }
            }
            (actual, expected) => {
                panic!(
                    "match/no-match mismatch for case '{}': actual={actual:?} golden={expected:?}",
                    case.name
                );
            }
        }
    }

    println!(
        "parity: {} cases ({} bit-identical, {} within 1e-9, {} no-match); mode={}",
        cases.len(),
        bit_identical,
        tolerance_only,
        no_match_count,
        if strict_bits {
            "strict bits"
        } else {
            "tolerance 1e-9"
        }
    );
}

/// Print the current results in the format used by `GOLDENS`.
#[test]
#[ignore = "golden capture helper; run with --ignored --nocapture"]
fn capture_goldens() {
    let cases = build_cases();
    println!("const GOLDENS: &[Golden] = &[");
    for case in &cases {
        match case.run() {
            Some((score, pos)) => {
                println!(
                    "    Golden {{ case: \"{}\", result: Some(([{}, {}], {:?})) }}, // bits=0x{:016x}",
                    case.name,
                    pos[0],
                    pos[1],
                    score,
                    score.to_bits()
                );
            }
            None => {
                println!("    Golden {{ case: \"{}\", result: None }},", case.name);
            }
        }
    }
    println!("];");
}
