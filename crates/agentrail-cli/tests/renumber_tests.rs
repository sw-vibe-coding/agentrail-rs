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
fn reorder_refuses_while_numbers_collide_and_takes_a_slug_after() {
    let tmp = tempdir().unwrap();
    merged_lanes(tmp.path());
    add(tmp.path(), 4, "icon-fix", StepStatus::Pending);

    let out = agentrail(tmp.path(), &["reorder", "icon-fix", "--to", "3"]);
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
