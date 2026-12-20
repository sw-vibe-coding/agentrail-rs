use agentrail_core::error::{Error, Result};
use agentrail_store::{renumber, saga};
use std::path::Path;

pub struct RenumberArgs<'a> {
    /// Move the colliding pending steps after the highest number.
    pub fix: bool,
    /// Move this one step (slug or `NNN-slug`), whatever its status.
    pub step: Option<&'a str>,
    /// With `step`: the unused number to give it.
    pub to: Option<u32>,
    pub dry_run: bool,
}

/// Returns exit code: 0 = every step has its own number, 1 = some steps
/// still share one.
pub fn run(saga_path: &Path, args: &RenumberArgs<'_>) -> Result<u8> {
    // Fail early, with the usual message, when there is no saga here.
    saga::load_saga(saga_path)?;

    if let Some(reference) = args.step {
        return move_one(saga_path, reference, args);
    }
    if args.dry_run && !args.fix {
        return Err(Error::Other(
            "--dry-run previews a change: use it with --fix or --step".into(),
        ));
    }

    let report = if args.fix {
        renumber::fix(saga_path, args.dry_run)?
    } else {
        renumber::check(saga_path)?
    };

    print_found(&report);
    if !report.gaps.is_empty() {
        println!("Unused numbers (harmless): {}", format_ranges(&report.gaps));
    }
    if report.duplicates.is_empty() {
        println!("Every step has its own number.");
        return Ok(0);
    }
    println!();

    if !args.fix {
        println!(
            "{} number(s) are shared. A number no longer names one step:",
            report.duplicates.len()
        );
        println!("  agentrail renumber --fix --dry-run     # preview");
        println!("  agentrail renumber --fix               # move the pending ones to the end");
        println!("  agentrail renumber --step NNN-slug     # move one step, even a finished one");
        println!("  Or name a step by slug or NNN-slug wherever a number goes.");
        return Ok(1);
    }

    print_moves(&report, args.dry_run);
    for s in &report.unresolved {
        println!("kept   {s}: started or finished, so --fix leaves its number alone");
    }
    if !report.unresolved.is_empty() {
        println!();
        println!("To move one of the kept steps anyway, name it:");
        println!("  agentrail renumber --step NNN-slug [--to N]");
    }
    if !args.dry_run && !report.moves.is_empty() {
        println!();
        println!("Commit the change:  git add -A .agentrail/");
    }
    Ok(if report.unresolved.is_empty() { 0 } else { 1 })
}

fn move_one(saga_path: &Path, reference: &str, args: &RenumberArgs<'_>) -> Result<u8> {
    let report = renumber::move_one(saga_path, reference, args.to, args.dry_run)?;
    print_moves(&report, args.dry_run);
    if args.dry_run {
        return Ok(0);
    }
    println!();
    println!("Commit the change:  git add -A .agentrail/");

    let after = renumber::check(saga_path)?;
    if after.duplicates.is_empty() {
        return Ok(0);
    }
    println!();
    println!("Still shared:");
    print_found(&after);
    Ok(1)
}

fn print_found(report: &renumber::Report) {
    for d in &report.duplicates {
        println!("Number {:03} is shared by:", d.number);
        for s in &d.steps {
            println!("  {s}");
        }
    }
}

fn print_moves(report: &renumber::Report, dry_run: bool) {
    let verb = if dry_run { "would move" } else { "moved" };
    for m in &report.moves {
        println!("{verb}  {:03}-{} -> {:03}-{}", m.from, m.slug, m.to, m.slug);
    }
    if let Some((old, new)) = report.cursor {
        println!("Cursor {verb} {old:03} -> {new:03}.");
    }
}

/// `1-43, 50` for a sorted list of numbers.
fn format_ranges(numbers: &[u32]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < numbers.len() {
        let start = numbers[i];
        let mut end = start;
        while i + 1 < numbers.len() && numbers[i + 1] == end + 1 {
            i += 1;
            end = numbers[i];
        }
        parts.push(if start == end {
            format!("{start}")
        } else {
            format!("{start}-{end}")
        });
        i += 1;
    }
    parts.join(", ")
}
