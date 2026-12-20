//! Duplicate step numbers, and giving each step its own number again.
//!
//! Two agents on two branches each number their steps from where the saga
//! stood. When both lanes land in one `.agentrail/steps/`, two steps can
//! hold the same number: `045-drives-report` and `045-sudoku-demo`. The
//! directories do not collide, but every command that takes a number is
//! then ambiguous, and `insert`/`reorder` only move the collision along.
//!
//! [`check`] reports duplicates (and gaps, which are harmless). [`fix`]
//! moves the colliding *pending* steps after the highest number, keeping
//! their order. A step that was started or finished never moves: its
//! number is in commit messages, transcripts and people's heads. When two
//! such steps share a number, [`move_one`] moves one the caller names.

use crate::{saga, step};
use agentrail_core::error::{Error, Result};
use agentrail_core::{StepConfig, StepStatus};
use std::path::Path;

/// One number held by several steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Duplicate {
    pub number: u32,
    /// `NNN-slug [status]` for each step holding it.
    pub steps: Vec<String>,
}

/// One step given a new number.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub slug: String,
    pub from: u32,
    pub to: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Duplicates found before any fix.
    pub duplicates: Vec<Duplicate>,
    /// Numbers between 1 and the highest step with no step. Informational.
    pub gaps: Vec<u32>,
    /// Steps moved (or, in a dry run, that would move).
    pub moves: Vec<Move>,
    /// Steps still sharing a number after the fix: each was started or
    /// finished, so it stays where it is. `NNN-slug [status]`.
    pub unresolved: Vec<String>,
    /// The cursor's old and new number, when the fix moved it.
    pub cursor: Option<(u32, u32)>,
}

fn describe(s: &StepConfig) -> String {
    format!("{} [{}]", step::label(s), s.status)
}

/// Which step keeps a shared number: finished work first, then work in
/// hand, then by slug so the choice is stable.
fn keep_rank(s: &StepConfig) -> u8 {
    match s.status {
        StepStatus::Completed => 0,
        StepStatus::InProgress => 1,
        StepStatus::Blocked => 2,
        StepStatus::Pending => 3,
    }
}

/// Report duplicate numbers and gaps without changing anything.
pub fn check(saga_path: &Path) -> Result<Report> {
    let saga_dir = saga::saga_dir(saga_path);
    let duplicates = step::duplicates(&saga_dir)?
        .into_iter()
        .map(|(number, steps)| Duplicate {
            number,
            steps: steps.iter().map(describe).collect(),
        })
        .collect();

    let numbers: std::collections::BTreeSet<u32> = step::list_steps(&saga_dir)?
        .iter()
        .map(|(_, s)| s.number)
        .collect();
    let max = numbers.iter().next_back().copied().unwrap_or(0);
    let gaps = (1..=max).filter(|n| !numbers.contains(n)).collect();

    Ok(Report {
        duplicates,
        gaps,
        ..Report::default()
    })
}

/// Give each colliding pending step its own number after the highest one.
///
/// Within a shared number one step stays (see [`keep_rank`]); the other
/// *pending* steps move, in number-then-slug order. A step that is
/// completed, in progress or blocked never moves and is listed in
/// `unresolved` if it still shares its number.
///
/// If the cursor pointed at a step that moved, it goes to the first open
/// step at or after its old number, so steps in between are not stranded;
/// with nothing open in between, that is the moved step itself.
pub fn fix(saga_path: &Path, dry_run: bool) -> Result<Report> {
    let mut report = check(saga_path)?;
    let saga_dir = saga::saga_dir(saga_path);
    let steps_dir = saga_dir.join("steps");
    let mut config = saga::load_saga(saga_path)?;

    let max = step::list_steps(&saga_dir)?
        .iter()
        .map(|(_, s)| s.number)
        .max()
        .unwrap_or(0);
    let pointed = if config.current_step > 0 {
        step::find_step_dir(&saga_dir, config.current_step).ok()
    } else {
        None
    };

    let mut next = max + 1;
    let mut cursor_moved = false;
    for (number, mut steps) in step::duplicates(&saga_dir)? {
        steps.sort_by(|a, b| (keep_rank(a), &a.slug).cmp(&(keep_rank(b), &b.slug)));
        for s in steps.into_iter().skip(1) {
            if s.status != StepStatus::Pending {
                report.unresolved.push(describe(&s));
                continue;
            }
            let old_dir = step::step_dir(&saga_dir, number, &s.slug);
            if pointed.as_deref() == Some(old_dir.as_path()) {
                cursor_moved = true;
            }
            if !dry_run {
                let new_dir = steps_dir.join(format!("{:03}-{}", next, s.slug));
                std::fs::rename(&old_dir, &new_dir)?;
                let mut cfg = step::load_step(&new_dir)?;
                cfg.number = next;
                step::save_step(&new_dir, &cfg)?;
            }
            report.moves.push(Move {
                slug: s.slug,
                from: number,
                to: next,
            });
            next += 1;
        }
    }

    if cursor_moved {
        let old = config.current_step;
        let new = if dry_run {
            cursor_after(&saga_dir, old, &report.moves)?
        } else {
            step::next_open_after(&saga_dir, old.saturating_sub(1))?.unwrap_or(old)
        };
        if new != old {
            report.cursor = Some((old, new));
            if !dry_run {
                config.current_step = new;
                saga::save_saga(saga_path, &config)?;
            }
        }
    }

    Ok(report)
}

/// Give one named step a number nobody holds, whatever its status.
///
/// [`fix`] never moves a step that was started or finished, so two such
/// steps sharing a number stay that way. This is the deliberate way out:
/// the caller names the step and accepts that its number changes. `to`
/// defaults to one past the highest number and must be unused. The
/// header of the step's `transcript.md` is updated to the new name, and
/// the cursor follows if it pointed at this step.
pub fn move_one(
    saga_path: &Path,
    reference: &str,
    to: Option<u32>,
    dry_run: bool,
) -> Result<Report> {
    let mut report = check(saga_path)?;
    let saga_dir = saga::saga_dir(saga_path);
    let mut config = saga::load_saga(saga_path)?;
    let (old_dir, cfg) = step::resolve(&saga_dir, reference)?;

    let all = step::list_steps(&saga_dir)?;
    let max = all.iter().map(|(_, s)| s.number).max().unwrap_or(0);
    let target = to.unwrap_or(max + 1);
    if target == 0 {
        return Err(Error::Other("step numbers start at 1".into()));
    }
    if target == cfg.number {
        return Err(Error::Other(format!(
            "{} already has number {target:03}",
            step::label(&cfg)
        )));
    }
    if let Some((_, holder)) = all.iter().find(|(_, s)| s.number == target) {
        return Err(Error::Other(format!(
            "number {target:03} is taken by {}: pick an unused number, or omit --to for {:03}",
            step::label(holder),
            max + 1
        )));
    }

    let pointed = config.current_step == cfg.number
        && step::find_step_dir(&saga_dir, config.current_step)
            .ok()
            .as_deref()
            == Some(old_dir.as_path());

    if !dry_run {
        let old_label = step::label(&cfg);
        let new_dir = step::step_dir(&saga_dir, target, &cfg.slug);
        std::fs::rename(&old_dir, &new_dir)?;
        let mut moved = step::load_step(&new_dir)?;
        moved.number = target;
        step::save_step(&new_dir, &moved)?;

        let transcript = new_dir.join(crate::digest::TRANSCRIPT_FILE);
        if let Ok(body) = std::fs::read_to_string(&transcript) {
            let old_title = format!("# Transcript: step {old_label}\n");
            if body.starts_with(&old_title) {
                let new_title = format!("# Transcript: step {}\n", step::label(&moved));
                std::fs::write(&transcript, body.replacen(&old_title, &new_title, 1))?;
            }
        }
        if pointed {
            config.current_step = target;
            saga::save_saga(saga_path, &config)?;
        }
    }
    if pointed {
        report.cursor = Some((cfg.number, target));
    }
    report.moves.push(Move {
        slug: cfg.slug.clone(),
        from: cfg.number,
        to: target,
    });
    Ok(report)
}

/// Where the cursor would go in a dry run: the first open step at or
/// after `old`, with the planned moves applied.
fn cursor_after(saga_dir: &Path, old: u32, moves: &[Move]) -> Result<u32> {
    let mut open: Vec<u32> = step::list_steps(saga_dir)?
        .into_iter()
        .map(|(_, s)| s)
        .filter(step::is_open)
        .map(|s| {
            moves
                .iter()
                .find(|m| m.from == s.number && m.slug == s.slug)
                .map_or(s.number, |m| m.to)
        })
        .filter(|n| *n >= old)
        .collect();
    open.sort_unstable();
    Ok(open.first().copied().unwrap_or(old))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentrail_core::StepRole;
    use tempfile::tempdir;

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

    fn set_cursor(root: &Path, n: u32) {
        let mut config = saga::load_saga(root).unwrap();
        config.current_step = n;
        saga::save_saga(root, &config).unwrap();
    }

    fn names(root: &Path) -> Vec<String> {
        step::list_steps(&saga::saga_dir(root))
            .unwrap()
            .iter()
            .map(|(p, s)| {
                assert_eq!(
                    p.file_name().unwrap().to_str().unwrap(),
                    step::label(s),
                    "directory name and step.toml number agree"
                );
                step::label(s)
            })
            .collect()
    }

    /// The forthlet case: a completed and a pending step share 45, with
    /// more steps after them.
    fn two_lanes(root: &Path) {
        saga::init_saga(root, "s", "plan").unwrap();
        add(root, 44, "docs", StepStatus::Completed);
        add(root, 45, "drives-report", StepStatus::Completed);
        add(root, 45, "sudoku-demo", StepStatus::Pending);
        add(root, 46, "build-fix", StepStatus::Pending);
        add(root, 47, "icon-fix", StepStatus::Pending);
    }

    #[test]
    fn check_reports_duplicates_and_gaps_and_changes_nothing() {
        let tmp = tempdir().unwrap();
        two_lanes(tmp.path());
        let before = names(tmp.path());

        let report = check(tmp.path()).unwrap();
        assert_eq!(report.duplicates.len(), 1);
        assert_eq!(report.duplicates[0].number, 45);
        assert_eq!(
            report.duplicates[0].steps,
            vec!["045-drives-report [completed]", "045-sudoku-demo [pending]"]
        );
        assert_eq!(report.gaps, (1..=43).collect::<Vec<u32>>());
        assert!(report.moves.is_empty());
        assert_eq!(names(tmp.path()), before);
    }

    #[test]
    fn a_clean_saga_has_nothing_to_report() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "a", StepStatus::Completed);
        add(tmp.path(), 2, "b", StepStatus::Pending);
        assert_eq!(check(tmp.path()).unwrap(), Report::default());
        assert_eq!(fix(tmp.path(), false).unwrap(), Report::default());
    }

    #[test]
    fn fix_moves_the_pending_step_after_the_highest_number() {
        let tmp = tempdir().unwrap();
        two_lanes(tmp.path());
        set_cursor(tmp.path(), 44);

        let report = fix(tmp.path(), false).unwrap();
        assert_eq!(
            report.moves,
            vec![Move {
                slug: "sudoku-demo".into(),
                from: 45,
                to: 48
            }]
        );
        assert!(report.unresolved.is_empty());
        assert_eq!(report.cursor, None);
        assert_eq!(
            names(tmp.path()),
            vec![
                "044-docs",
                "045-drives-report",
                "046-build-fix",
                "047-icon-fix",
                "048-sudoku-demo"
            ]
        );
        assert!(check(tmp.path()).unwrap().duplicates.is_empty());
        assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 44);
    }

    #[test]
    fn dry_run_plans_the_same_moves_and_writes_nothing() {
        let tmp = tempdir().unwrap();
        two_lanes(tmp.path());
        set_cursor(tmp.path(), 45);
        let before = names(tmp.path());

        let planned = fix(tmp.path(), true).unwrap();
        assert_eq!(names(tmp.path()), before);
        assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 45);

        let done = fix(tmp.path(), false).unwrap();
        assert_eq!(planned, done);
    }

    #[test]
    fn cursor_on_a_moved_step_goes_to_the_first_open_step_from_there() {
        let tmp = tempdir().unwrap();
        two_lanes(tmp.path());
        // The cursor at 45 points at sudoku: the other 45 is finished.
        set_cursor(tmp.path(), 45);

        let report = fix(tmp.path(), false).unwrap();
        // 46 and 47 are open and come first; sudoku is now 48.
        assert_eq!(report.cursor, Some((45, 46)));
        assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 46);
    }

    #[test]
    fn cursor_follows_the_moved_step_when_nothing_open_lies_between() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "a", StepStatus::Completed);
        add(tmp.path(), 1, "b", StepStatus::Pending);
        add(tmp.path(), 2, "c", StepStatus::Completed);
        set_cursor(tmp.path(), 1);

        let report = fix(tmp.path(), false).unwrap();
        assert_eq!(report.cursor, Some((1, 3)));
        assert_eq!(names(tmp.path()), vec!["001-a", "002-c", "003-b"]);
    }

    #[test]
    fn several_pending_steps_keep_their_order() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "lane-a-one", StepStatus::Pending);
        add(tmp.path(), 1, "lane-b-one", StepStatus::Pending);
        add(tmp.path(), 2, "lane-a-two", StepStatus::Pending);
        add(tmp.path(), 2, "lane-b-two", StepStatus::Pending);
        set_cursor(tmp.path(), 1);

        let report = fix(tmp.path(), false).unwrap();
        assert_eq!(
            names(tmp.path()),
            vec![
                "001-lane-a-one",
                "002-lane-a-two",
                "003-lane-b-one",
                "004-lane-b-two"
            ]
        );
        // The cursor pointed at lane-a-one, which stayed.
        assert_eq!(report.cursor, None);
    }

    #[test]
    fn started_and_finished_steps_never_move() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 3, "done-a", StepStatus::Completed);
        add(tmp.path(), 3, "done-b", StepStatus::Completed);
        add(tmp.path(), 3, "in-hand", StepStatus::InProgress);
        add(tmp.path(), 3, "todo", StepStatus::Pending);

        let report = fix(tmp.path(), false).unwrap();
        assert_eq!(
            report.moves,
            vec![Move {
                slug: "todo".into(),
                from: 3,
                to: 4
            }]
        );
        assert_eq!(
            report.unresolved,
            vec!["003-done-b [completed]", "003-in-hand [in-progress]"]
        );
        assert_eq!(check(tmp.path()).unwrap().duplicates.len(), 1);
    }

    #[test]
    fn fix_is_idempotent() {
        let tmp = tempdir().unwrap();
        two_lanes(tmp.path());
        fix(tmp.path(), false).unwrap();
        let after = names(tmp.path());
        let again = fix(tmp.path(), false).unwrap();
        assert!(again.moves.is_empty());
        assert_eq!(names(tmp.path()), after);
    }
    #[test]
    fn move_one_gives_a_finished_step_the_next_number() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "trace-parens", StepStatus::Completed);
        add(tmp.path(), 1, "in-memory", StepStatus::Completed);
        add(tmp.path(), 2, "todo", StepStatus::Pending);
        set_cursor(tmp.path(), 2);
        let dir = step::step_dir(&saga::saga_dir(tmp.path()), 1, "in-memory");
        std::fs::write(
            dir.join("transcript.md"),
            "# Transcript: step 001-in-memory\n\n- commits: abc\n\nstep 001-in-memory in the body\n",
        )
        .unwrap();

        // --fix cannot help: both are finished.
        assert!(fix(tmp.path(), false).unwrap().moves.is_empty());

        let planned = move_one(tmp.path(), "in-memory", None, true).unwrap();
        assert_eq!(names(tmp.path()).len(), 3);
        let report = move_one(tmp.path(), "001-in-memory", None, false).unwrap();
        assert_eq!(planned, report);
        assert_eq!(
            report.moves,
            vec![Move {
                slug: "in-memory".into(),
                from: 1,
                to: 3
            }]
        );
        assert_eq!(report.cursor, None);
        assert_eq!(
            names(tmp.path()),
            vec!["001-trace-parens", "002-todo", "003-in-memory"]
        );
        let moved = step::step_dir(&saga::saga_dir(tmp.path()), 3, "in-memory");
        assert_eq!(
            step::load_step(&moved).unwrap().status,
            StepStatus::Completed
        );
        assert_eq!(
            std::fs::read_to_string(moved.join("transcript.md")).unwrap(),
            "# Transcript: step 003-in-memory\n\n- commits: abc\n\nstep 001-in-memory in the body\n"
        );
        assert!(check(tmp.path()).unwrap().duplicates.is_empty());
    }

    #[test]
    fn move_one_takes_an_unused_number_and_refuses_a_used_one() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "a", StepStatus::Completed);
        add(tmp.path(), 1, "b", StepStatus::Completed);
        add(tmp.path(), 3, "c", StepStatus::Pending);

        let err = move_one(tmp.path(), "b", Some(3), false).unwrap_err();
        assert!(err.to_string().contains("taken by 003-c"), "{err}");
        assert!(move_one(tmp.path(), "b", Some(1), false).is_err());
        assert!(move_one(tmp.path(), "b", Some(0), false).is_err());
        // A bare number two steps share does not name one.
        assert!(move_one(tmp.path(), "1", Some(2), false).is_err());

        move_one(tmp.path(), "b", Some(2), false).unwrap();
        assert_eq!(names(tmp.path()), vec!["001-a", "002-b", "003-c"]);
    }

    #[test]
    fn move_one_takes_the_cursor_along() {
        let tmp = tempdir().unwrap();
        saga::init_saga(tmp.path(), "s", "plan").unwrap();
        add(tmp.path(), 1, "a", StepStatus::Completed);
        add(tmp.path(), 2, "b", StepStatus::InProgress);
        set_cursor(tmp.path(), 2);

        let report = move_one(tmp.path(), "2", Some(5), false).unwrap();
        assert_eq!(report.cursor, Some((2, 5)));
        assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 5);
    }
}
