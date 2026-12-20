use agentrail_core::error::{Error, Result};
use agentrail_store::{saga, step};
use std::path::Path;

/// Move an existing pending/in-progress step to a new position.
pub fn run(saga_path: &Path, step_ref: &str, to: u32) -> Result<()> {
    let mut config = saga::load_saga(saga_path)?;
    let saga_dir = saga::saga_dir(saga_path);

    let from = step::resolve(&saga_dir, step_ref)?.1.number;

    // Positions are numbers: a move that starts at, ends at or sweeps
    // across a number two steps share cannot say which step it means and
    // would only carry the collision along. A shared number outside the
    // range is not touched and does not block the move.
    let (lo, hi) = (from.min(to), from.max(to));
    if let Some((number, steps)) = step::duplicates(&saga_dir)?
        .into_iter()
        .find(|(n, _)| (lo..=hi).contains(n))
    {
        let names: Vec<String> = steps.iter().map(step::label).collect();
        return Err(Error::Other(format!(
            "steps {} share number {number:03}, inside the range this move touches \
             ({lo:03}..={hi:03}): run `agentrail renumber --fix`, or move one of them with \
             `agentrail renumber --step NNN-slug`, first",
            names.join(" and ")
        )));
    }

    step::move_step(&saga_dir, from, to)?;

    let old_current = config.current_step;
    let new_current = saga::cursor_after_move(old_current, from, to);
    // Preemption: a different step crossed over the cursor from behind and
    // now sits at `to`. `cursor_after_move` returns `to` both for identity
    // (old_current == from) and preemption (old_current != from); the latter
    // is the case worth announcing.
    let preempted =
        new_current == to && old_current != 0 && old_current != from && old_current != to;
    if new_current != old_current {
        config.current_step = new_current;
        saga::save_saga(saga_path, &config)?;
    }

    println!("Moved step {:03} -> {:03}.", from, to);
    if preempted {
        println!(
            "Focus moved to step {:03} (preempted previous cursor at step {:03}).",
            to, old_current
        );
    }
    Ok(())
}
