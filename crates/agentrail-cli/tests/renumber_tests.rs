//! `agentrail renumber` and step references by slug, end to end: two
//! lanes merged into one saga leave two steps numbered 2.

use agentrail_core::{StepRole, StepStatus};
use agentrail_store::{saga, step};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

fn agentrail(repo: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_agentrail"))
        .arg("--saga")
        .arg(repo)
        .args(args)
        .env("HOME", repo.join("home"))
        .env("AGENTRAIL_SESSIONS_DIR", repo.join("home/sessions"))
        .output()
        .expect("run agentrail")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn add(root: &Path, number: u32, slug: &str, status: StepStatus) {
    let saga_dir = saga::saga_dir(root);
    let dir = step::create_step(&step::CreateStepParams {
        saga_dir: &saga_dir,
        number,
        slug,
        prompt: "p",
        description: "d",
        role: StepRole::Production,
        context_files: &[],
        task_type: None,
        job_spec: None,
    })
    .unwrap();
    let mut cfg = step::load_step(&dir).unwrap();
    cfg.status = status;
    step::save_step(&dir, &cfg).unwrap();
}

/// 001 done; 002 held by a finished step and a pending one; 003 pending.
fn merged_lanes(root: &Path) {
    saga::init_saga(root, "s", "plan").unwrap();
    add(root, 1, "setup", StepStatus::Completed);
    add(root, 2, "drives-report", StepStatus::Completed);
    add(root, 2, "sudoku-demo", StepStatus::Pending);
    add(root, 3, "build-fix", StepStatus::Pending);
    let mut config = saga::load_saga(root).unwrap();
    config.current_step = 3;
    saga::save_saga(root, &config).unwrap();
}

fn dirs(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(".agentrail/steps"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn check_lists_the_shared_number_and_exits_1() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());

    let out = agentrail(tmp.path(), &["renumber"]);
    let t = text(&out);
    assert_eq!(out.status.code(), Some(1), "{t}");
    assert!(t.contains("Number 002 is shared by:"), "{t}");
    assert!(t.contains("002-drives-report [completed]"), "{t}");
    assert!(t.contains("002-sudoku-demo [pending]"), "{t}");
    assert!(t.contains("agentrail renumber --fix"), "{t}");
    assert_eq!(dirs(tmp.path()).len(), 4, "check changes nothing");
}

#[test]
fn fix_moves_the_pending_step_to_the_end_and_then_checks_clean() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());

    let preview = agentrail(tmp.path(), &["renumber", "--fix", "--dry-run"]);
    let t = text(&preview);
    assert_eq!(preview.status.code(), Some(0), "{t}");
    assert!(
        t.contains("would move  002-sudoku-demo -> 004-sudoku-demo"),
        "{t}"
    );
    assert!(dirs(tmp.path()).contains(&"002-sudoku-demo".to_string()));

    let out = agentrail(tmp.path(), &["renumber", "--fix"]);
    let t = text(&out);
    assert_eq!(out.status.code(), Some(0), "{t}");
    assert!(
        t.contains("moved  002-sudoku-demo -> 004-sudoku-demo"),
        "{t}"
    );
    assert_eq!(
        dirs(tmp.path()),
        vec![
            "001-setup",
            "002-drives-report",
            "003-build-fix",
            "004-sudoku-demo"
        ]
    );

    let out = agentrail(tmp.path(), &["renumber"]);
    let t = text(&out);
    assert_eq!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("Every step has its own number."), "{t}");
}

#[test]
fn dry_run_needs_fix() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    let out = agentrail(tmp.path(), &["renumber", "--dry-run"]);
    assert_ne!(out.status.code(), Some(0));
}

#[test]
fn status_and_next_point_at_the_shared_number() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    for cmd in ["status", "next"] {
        let t = text(&agentrail(tmp.path(), &[cmd]));
        assert!(t.contains("Shared numbers:"), "{cmd}: {t}");
        assert!(
            t.contains("002-drives-report, 002-sudoku-demo"),
            "{cmd}: {t}"
        );
    }
}

#[test]
fn a_bare_number_that_two_steps_share_is_refused_with_the_names() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());

    let out = agentrail(tmp.path(), &["edit", "2", "--prompt", "new"]);
    let t = text(&out);
    assert_ne!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("ambiguous"), "{t}");
    assert!(t.contains("002-drives-report and 002-sudoku-demo"), "{t}");
}

#[test]
fn a_slug_or_full_name_picks_one_of_two_steps_with_the_same_number() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    let saga_dir = saga::saga_dir(tmp.path());

    let out = agentrail(tmp.path(), &["edit", "sudoku-demo", "--prompt", "by slug"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let prompt = std::fs::read_to_string(saga_dir.join("steps/002-sudoku-demo/prompt.md")).unwrap();
    assert_eq!(prompt, "by slug");

    let out = agentrail(
        tmp.path(),
        &[
            "close",
            "002-sudoku-demo",
            "--summary",
            "done in the other lane",
            "--elsewhere",
            "lane b",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let closed = step::load_step(&saga_dir.join("steps/002-sudoku-demo")).unwrap();
    assert_eq!(closed.status, StepStatus::Completed);
    assert_eq!(closed.done_elsewhere.as_deref(), Some("lane b"));

    // The other step numbered 2 was not touched.
    assert!(!saga_dir.join("steps/002-drives-report/summary.md").exists());
}

#[test]
fn an_unknown_step_reference_says_so() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    let out = agentrail(tmp.path(), &["reserve", "no-such-step", "--for", "x"]);
    let t = text(&out);
    assert_ne!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("no step matches \"no-such-step\""), "{t}");
}

#[test]
fn reorder_refuses_across_a_shared_number_and_takes_a_slug_after() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    add(tmp.path(), 4, "icon-fix", StepStatus::Pending);

    let out = agentrail(tmp.path(), &["reorder", "icon-fix", "--to", "2"]);
    let t = text(&out);
    assert_ne!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("agentrail renumber --fix"), "{t}");

    assert_eq!(
        agentrail(tmp.path(), &["renumber", "--fix"]).status.code(),
        Some(0)
    );
    // Now 3 build-fix, 4 icon-fix, 5 sudoku-demo.
    let out = agentrail(tmp.path(), &["reorder", "sudoku-demo", "--to", "3"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        dirs(tmp.path()),
        vec![
            "001-setup",
            "002-drives-report",
            "003-sudoku-demo",
            "004-build-fix",
            "005-icon-fix"
        ]
    );
}

/// 001 and 002 are each held by two finished steps (the X_eTaL case:
/// nothing `--fix` may move), then 003 and 004 are pending.
fn two_finished_pairs(root: &Path) {
    saga::init_saga(root, "s", "plan").unwrap();
    add(root, 1, "trace-parens", StepStatus::Completed);
    add(root, 1, "in-memory", StepStatus::Completed);
    add(root, 2, "rank-fill", StepStatus::Completed);
    add(root, 2, "rank-empty", StepStatus::Completed);
    add(root, 3, "index", StepStatus::Pending);
    add(root, 4, "words", StepStatus::Pending);
    let mut config = saga::load_saga(root).unwrap();
    config.current_step = 3;
    saga::save_saga(root, &config).unwrap();
}

#[test]
fn reorder_works_when_the_shared_number_is_outside_the_move() {
    let tmp = tempdir().unwrap();
    two_finished_pairs(tmp.path());

    let out = agentrail(tmp.path(), &["reorder", "words", "--to", "3"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(dirs(tmp.path()).contains(&"003-words".to_string()));
    assert!(dirs(tmp.path()).contains(&"004-index".to_string()));
}

#[test]
fn fix_keeps_finished_steps_and_says_how_to_move_one() {
    let tmp = tempdir().unwrap();
    two_finished_pairs(tmp.path());
    let before = dirs(tmp.path());

    let out = agentrail(tmp.path(), &["renumber", "--fix"]);
    let t = text(&out);
    assert_eq!(out.status.code(), Some(1), "{t}");
    assert!(t.contains("kept   001-trace-parens [completed]"), "{t}");
    assert!(t.contains("agentrail renumber --step NNN-slug"), "{t}");
    assert_eq!(dirs(tmp.path()), before);
}

#[test]
fn step_moves_a_finished_step_and_reports_what_is_still_shared() {
    let tmp = tempdir().unwrap();
    two_finished_pairs(tmp.path());

    let preview = agentrail(
        tmp.path(),
        &["renumber", "--step", "001-in-memory", "--dry-run"],
    );
    let t = text(&preview);
    assert_eq!(preview.status.code(), Some(0), "{t}");
    assert!(
        t.contains("would move  001-in-memory -> 005-in-memory"),
        "{t}"
    );
    assert!(dirs(tmp.path()).contains(&"001-in-memory".to_string()));

    // One pair fixed, the other still shared: exit 1 and say which.
    let out = agentrail(tmp.path(), &["renumber", "--step", "in-memory"]);
    let t = text(&out);
    assert_eq!(out.status.code(), Some(1), "{t}");
    assert!(t.contains("moved  001-in-memory -> 005-in-memory"), "{t}");
    assert!(t.contains("Still shared:"), "{t}");
    assert!(t.contains("Number 002 is shared by:"), "{t}");
    assert!(!t.contains("Number 001"), "{t}");

    let out = agentrail(
        tmp.path(),
        &["renumber", "--step", "rank-empty", "--to", "6"],
    );
    let t = text(&out);
    assert_eq!(out.status.code(), Some(0), "{t}");
    assert_eq!(
        dirs(tmp.path()),
        vec![
            "001-trace-parens",
            "002-rank-fill",
            "003-index",
            "004-words",
            "005-in-memory",
            "006-rank-empty"
        ]
    );
    let saga_dir = saga::saga_dir(tmp.path());
    let moved = step::load_step(&saga_dir.join("steps/006-rank-empty")).unwrap();
    assert_eq!(moved.number, 6);
    assert_eq!(moved.status, StepStatus::Completed);
    assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 3);
    assert_eq!(agentrail(tmp.path(), &["renumber"]).status.code(), Some(0));
}

#[test]
fn step_refuses_a_number_in_use_and_a_bare_shared_number() {
    let tmp = tempdir().unwrap();
    two_finished_pairs(tmp.path());

    let out = agentrail(
        tmp.path(),
        &["renumber", "--step", "in-memory", "--to", "3"],
    );
    let t = text(&out);
    assert_ne!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("taken by 003-index"), "{t}");

    let out = agentrail(tmp.path(), &["renumber", "--step", "1"]);
    let t = text(&out);
    assert_ne!(out.status.code(), Some(0), "{t}");
    assert!(t.contains("ambiguous"), "{t}");

    // --to belongs to --step, and --step excludes --fix.
    assert_ne!(
        agentrail(tmp.path(), &["renumber", "--to", "9"])
            .status
            .code(),
        Some(0)
    );
    assert_ne!(
        agentrail(tmp.path(), &["renumber", "--fix", "--step", "in-memory"])
            .status
            .code(),
        Some(0)
    );
}
