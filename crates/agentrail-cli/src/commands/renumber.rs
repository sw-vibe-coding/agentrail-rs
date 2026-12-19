use agentrail_core::error::Result;
use agentrail_store::{renumber, saga};
use std::path::Path;

/// Returns exit code: 0 = every step has its own number, 1 = some steps
/// still share one.
pub fn run(saga_path: &Path, fix: bool, dry_run: bool) -> Result<u8> {
    // Fail early, with the usual message, when there is no saga here.
    saga::load_saga(saga_path)?;

    let report = if fix {
        renumber::fix(saga_path, dry_run)?
    } else {
        renumber::check(saga_path)?
    };

    for d in &report.duplicates {
        println!("Number {:03} is shared by:", d.number);
        for s in &d.steps {
            println!("  {s}");
        }
    }
    if !report.gaps.is_empty() {
        println!("Unused numbers (harmless): {}", format_ranges(&report.gaps));
    }

    if report.duplicates.is_empty() {
        println!("Every step has its own number.");
        return Ok(0);
    }
    println!();

    if !fix {
        println!(
            "{} number(s) are shared. A number no longer names one step:",
            report.duplicates.len()
        );
        println!("  agentrail renumber --fix --dry-run   # preview");
        println!("  agentrail renumber --fix             # move the pending ones to the end");
        println!("  Or name a step by slug or NNN-slug wherever a number goes.");
        return Ok(1);
    }

    let verb = if dry_run { "would move" } else { "moved" };
    for m in &report.moves {
        println!("{verb}  {:03}-{} -> {:03}-{}", m.from, m.slug, m.to, m.slug);
    }
    if let Some((old, new)) = report.cursor {
        println!(
            "Cursor {} {old:03} -> {new:03}.",
            if dry_run { "would move" } else { "moved" }
        );
    }
    for s in &report.unresolved {
        println!("kept   {s}: started or finished, so its number is history");
    }
    if !dry_run && !report.moves.is_empty() {
        println!();
        println!("Commit the change:  git add -A .agentrail/");
    }
    Ok(if report.unresolved.is_empty() { 0 } else { 1 })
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
