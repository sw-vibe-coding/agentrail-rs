use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::LazyLock;

use agentrail_cli::commands;

static VERSION: LazyLock<String> = LazyLock::new(|| {
    let version = env!("CARGO_PKG_VERSION");
    let commit = env!("BUILD_COMMIT");
    let commit_full = env!("BUILD_COMMIT_FULL");
    let timestamp = env!("BUILD_TIMESTAMP");
    let host = env!("BUILD_HOST");
    format!(
        "{version}\n\
         Copyright (c) 2026 Michael A Wright\n\
         License: MIT\n\
         Repository: https://github.com/sw-vibe-coding/agentrail-rs\n\
         \n\
         Build Information:\n\
         {}\
         {}\
         {}",
        if !host.is_empty() {
            format!("  Host: {host}\n")
        } else {
            String::new()
        },
        if !commit.is_empty() {
            format!("  Commit: {commit} ({commit_full})\n")
        } else {
            String::new()
        },
        if !timestamp.is_empty() {
            format!("  Timestamp: {timestamp}\n")
        } else {
            String::new()
        },
    )
});

#[derive(Parser)]
#[command(name = "agentrail", version = &**VERSION)]
#[command(about = "Workflow CLI for keeping AI agents on track")]
struct Cli {
    /// Path to the project directory (default: current directory)
    #[arg(long, default_value = ".")]
    saga: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new saga
    Init {
        /// Name for the saga
        #[arg(long)]
        name: String,
        /// Plan: file path, literal text, or "-" for stdin
        #[arg(long)]
        plan: String,
        /// Mark this saga as retroactive (reconstructed from prior git history).
        /// `agentrail audit` will treat its commits as claimed when looking
        /// for gaps in future sagas.
        #[arg(long)]
        retroactive: bool,
    },
    /// Bootstrap a project: create saga, CLAUDE.md, and register domain
    Setup {
        /// Name for the saga
        #[arg(long)]
        name: String,
        /// Plan: file path, literal text, or "-" for stdin
        #[arg(long)]
        plan: String,
        /// Path to a domain repo to register
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add a step to the saga (for maintenance mode or ad-hoc tasks)
    Add {
        /// Step slug (short name)
        #[arg(long)]
        slug: String,
        /// Step prompt: text, file path, or "-" for stdin
        #[arg(long)]
        prompt: String,
        /// Step role (production, deterministic, validation, meta)
        #[arg(long, default_value = "production")]
        role: String,
        /// Task type for skill/trajectory lookup
        #[arg(long)]
        task_type: Option<String>,
        /// Git commit reference(s) to associate with this step. Accepts any
        /// revision git rev-parse understands: full SHA, short SHA, tag,
        /// `HEAD~N`, branch name, etc. References are resolved to their full
        /// 40-char commit SHA at add time (via `git rev-parse --verify
        /// <ref>^{commit}`) and stored canonically in `step.toml`, so
        /// `agentrail audit` matches them exactly against git history.
        /// Unresolvable references are rejected. Repeat the flag for
        /// multiple commits.
        #[arg(long = "commit")]
        commits: Vec<String>,
    },
    /// Show current saga state
    Status,
    /// Output current step prompt and context for a fresh agent session
    ///
    /// Also runs a briefing freshness check: if `.agentrail/instruction-lock.toml`
    /// or `.agentrail/instruction-profile.toml` exists, the embedded briefing
    /// hash is compared against the stamped block in CLAUDE.md / AGENTS.md.
    /// On drift, prints a stale-briefing banner and (if `auto_apply = true`
    /// in the user profile) rewrites the block in-place. Use `--strict` to
    /// refuse to proceed (exit 3) when stale.
    Next {
        /// Refuse to proceed when the briefing is stale (exit 3 instead of warn)
        #[arg(long)]
        strict: bool,
    },
    /// Mark the current step as in-progress
    Begin,
    /// Complete current step, optionally define next step
    Complete {
        /// Summary: text, file path, or "-" for stdin
        #[arg(long)]
        summary: Option<String>,
        /// Slug for the next step
        #[arg(long)]
        next_slug: Option<String>,
        /// Prompt for the next step: text, file path, or "-" for stdin
        #[arg(long)]
        next_prompt: Option<String>,
        /// Context file paths for next step
        #[arg(long, value_delimiter = ',')]
        next_context: Vec<String>,
        /// Role for the next step (meta, production, deterministic, validation)
        #[arg(long, default_value = "legacy")]
        next_role: String,
        /// Task type for the next step (e.g., "tts", "ffmpeg-concat")
        #[arg(long)]
        next_task_type: Option<String>,
        /// Planned future steps, each "slug: description"
        #[arg(long)]
        planned: Vec<String>,
        /// Mark the saga as complete
        #[arg(long)]
        done: bool,
        /// Reward for trajectory recording (-1, 0, or 1; default: 1)
        #[arg(long)]
        reward: Option<i8>,
        /// Actions taken (for trajectory recording; defaults to summary)
        #[arg(long)]
        actions: Option<String>,
        /// Failure mode identifier (for trajectory on failure)
        #[arg(long)]
        failure_mode: Option<String>,
    },
    /// View or update the saga plan
    Plan {
        /// Update plan: file path, literal text, or "-" for stdin
        #[arg(long)]
        update: Option<String>,
    },
    /// Show all step summaries
    History,
    /// Distill trajectories into a skill document
    Distill {
        /// Task type to distill (e.g., "tts", "ffmpeg-concat")
        task_type: String,
    },
    /// Auto-execute deterministic steps, pause at agent steps
    RunLoop,
    /// Mark current step as blocked
    Abort {
        /// Reason for blocking
        #[arg(long)]
        reason: Option<String>,
    },
    /// Insert a new pending step at a chosen position, shifting later steps up
    ///
    /// Use when a bug or unplanned task needs to slot in before existing
    /// pending work. The new step lands at position `after + 1`; every
    /// pending/in-progress step with a number greater than `after` shifts
    /// up by one (step.toml `number` and the on-disk `NNN-slug` directory
    /// name are both updated). The operation is refused if any step that
    /// would shift is already `Completed`, since completed steps anchor
    /// git-tracked history.
    ///
    /// Pass `--after 0` to prepend at position 1 (only works if step 1 is
    /// pending).
    ///
    /// Cursor semantic (preemption): if the new step lands at or before
    /// the current cursor, focus follows the new arrival — the inserted
    /// step becomes `current_step` and the previously focused step is
    /// pushed to `current_step + 1`. This matches the "drop in a blocker"
    /// use case. If the new step lands behind the cursor, focus is
    /// unchanged and the new step is queued as future work.
    Insert {
        /// Position to insert after (0 prepends). The new step becomes N+1.
        #[arg(long)]
        after: u32,
        /// Slug for the new step
        #[arg(long)]
        slug: String,
        /// Step prompt: text, file path, or "-" for stdin
        #[arg(long)]
        prompt: String,
        /// Step role (production, deterministic, validation, meta)
        #[arg(long, default_value = "production")]
        role: String,
        /// Task type for skill/trajectory lookup
        #[arg(long)]
        task_type: Option<String>,
    },
    /// Move an existing pending/in-progress step to a different position
    ///
    /// Renumbers the source step and shifts the intervening steps by one
    /// in the opposite direction. Refuses if the source or any intervening
    /// step is `Completed`.
    ///
    /// Cursor semantic: if the cursor was pointing at the moved step it
    /// follows to `--to`. Preemption — if the moved step was behind the
    /// cursor (`from > current_step`) and lands at or ahead of the
    /// cursor's new slot, focus follows the moved step. Otherwise the
    /// cursor tracks the intervening shift by identity.
    Reorder {
        /// Step to move: a number, a slug, or NNN-slug
        from: String,
        /// Target position (must not exceed the highest step number)
        #[arg(long)]
        to: u32,
    },
    /// Close a step out of order: it was done elsewhere
    ///
    /// Marks a pending, in-progress or blocked step completed without
    /// moving the cursor through it: a step finished in another lane,
    /// branch or repository, or before the saga noticed. Say where the
    /// work is: `--commit REF` (repeatable; commits in this repository,
    /// resolved like `add --commit`) and/or `--elsewhere WHERE` (free text,
    /// e.g. `X_eTaL-libraries@0f82f93`). HEAD is never recorded on its own,
    /// and no other step is touched. If it is the current step, the cursor
    /// moves to the next open step.
    Close {
        /// Step to close: a number, a slug, or NNN-slug
        step: String,
        /// Summary: text, file path, or "-" for stdin
        #[arg(long)]
        summary: String,
        /// Git commit reference(s) in this repository that did the work
        #[arg(long = "commit")]
        commits: Vec<String>,
        /// Where the work was done, when not in this repository
        #[arg(long)]
        elsewhere: Option<String>,
    },
    /// Correct a step that is not done yet: replace its prompt
    ///
    /// Rewrites prompt.md and the description `status` shows. A completed
    /// step's prompt is history and is refused (reopen it first).
    Edit {
        /// Step to edit: a number, a slug, or NNN-slug
        step: String,
        /// New prompt: text, file path, or "-" for stdin
        #[arg(long)]
        prompt: String,
    },
    /// Reserve a step for someone else (another lane, branch or repository)
    ///
    /// The cursor skips a reserved step and `complete` never lands on it,
    /// so it is not stranded behind the cursor while its owner works on
    /// it. `status` shows it as [r] with its owner. When the owner reports
    /// it done, `agentrail close` it; `agentrail unreserve` takes it back.
    Reserve {
        /// Step to reserve: a number, a slug, or NNN-slug
        step: String,
        /// Who owns it (a lane, branch or repository)
        #[arg(long = "for")]
        owner: String,
    },
    /// Take back a reserved step
    Unreserve {
        /// Step to unreserve: a number, a slug, or NNN-slug
        step: String,
    },
    /// Reopen a completed or blocked step
    ///
    /// Transitions the step back to InProgress, clears `completed_at`, and
    /// moves the saga cursor to it. The `commits` array is preserved, so
    /// any git-history linkage from the original completion stays intact —
    /// new work after reopen should be committed on top.
    Reopen {
        /// Step to reopen: a number, a slug, or NNN-slug
        step: String,
    },
    /// Archive current saga to .agentrail-archive/ and clear .agentrail/
    Archive {
        /// Optional reason for archiving (stored in archive-reason.txt)
        #[arg(long)]
        reason: Option<String>,
    },
    /// Compare git history with saga history, report gaps
    ///
    /// Walks first-parent git history on the current branch and matches
    /// commits to saga steps, either by the step's recorded commit hash
    /// (exact) or by timestamp window (heuristic fallback for legacy steps).
    /// Archived sagas' commits are treated as claimed and excluded from gap
    /// analysis.
    ///
    /// Default output is a markdown report with four sections: matched,
    /// orphan commits (no matching step), orphan steps (no matching commit),
    /// and working-tree changes. With `--emit-commands`, prints a shell
    /// script of suggested `agentrail add` lines for orphan commits,
    /// pre-seeded from commit subjects. Review and edit the slugs and
    /// prompts before running the script.
    ///
    /// Handles three cases:
    ///   1. Active saga with gaps: emits `add` lines for orphan commits.
    ///   2. No `.agentrail/` at all: emits `init --retroactive` followed by
    ///      one `add` per historical commit, for bootstrapping an old repo.
    ///   3. Clean: reports no gaps.
    Audit {
        /// Limit to commits after this git revision (e.g. "HEAD~50", "v1.0").
        /// When omitted, scans all first-parent history on the current branch.
        #[arg(long)]
        since: Option<String>,
        /// Emit a shell script of suggested `agentrail add` / `agentrail init`
        /// lines instead of a human-readable report. The script is a draft
        /// meant for human or agent review before execution — slugs and
        /// prompts are derived from commit subjects and usually need
        /// rewording.
        #[arg(long)]
        emit_commands: bool,
    },
    /// Save a point-in-time copy of .agentrail/ into the git object store
    ///
    /// Belt-and-suspenders recovery aid. Creates a proper git commit under
    /// `refs/agentrail/snapshots/<timestamp>` containing a snapshot of
    /// `.agentrail/` (and `.agentrail-archive/` if present), then points a
    /// ref at it so the blobs are reachable and survive `git gc`. The
    /// user's real `.git/index` is never touched — snapshot operations run
    /// against a throwaway index via `GIT_INDEX_FILE`, so there are no
    /// staged-file side effects and no races with pre-commit hooks.
    ///
    /// Intended use: run this manually before a risky agent operation, or
    /// after creating `.agentrail/` files you haven't yet committed, so
    /// that a stray `rm -rf` still has something to recover from. This is
    /// NOT a substitute for normal git tracking — it's a safety net for
    /// files that are not yet staged.
    ///
    /// Restore from a snapshot with a normal git command:
    ///   git restore --source=<ref> -- .agentrail .agentrail-archive
    ///
    /// `agentrail snapshot --list` shows existing snapshot refs.
    Snapshot {
        /// List existing snapshot refs instead of taking a new one
        #[arg(long)]
        list: bool,
    },
    /// Write AGENTS.example.md — an agent instructions template for agentrail
    ///
    /// Produces a self-contained Markdown file with the full session
    /// protocol, the rules for handling `.agentrail/`, and recovery
    /// guidance using `agentrail audit`. Drop it into any project that uses
    /// agentrail (rename to AGENTS.md, CLAUDE.md, .cursorrules, etc.) so
    /// that Claude Code, opencode, Cursor, and similar agents know how to
    /// use agentrail correctly.
    ///
    /// By default writes `AGENTS.example.md` in the project directory; use
    /// `--output` to pick a different path. Refuses to overwrite an
    /// existing file unless `--force` is passed.
    GenAgentsDoc {
        /// Path to write the template to (default: AGENTS.example.md in
        /// the project directory)
        #[arg(long)]
        output: Option<String>,
        /// Overwrite the target file if it already exists
        #[arg(long)]
        force: bool,
    },
    /// Generate a self-contained HTML report of saga state and open it
    ///
    /// Three tabs: Status (current saga + steps), History (archived
    /// sagas), Plans (pending steps ahead of the cursor). Per-step
    /// expansion shows prompt, summary, recorded commits (linked to
    /// GitHub when origin is github.com/<org>/<repo>), and recorded
    /// trajectories. Per-saga progress bars and a top-of-page summary
    /// strip surface "where am I" at a glance.
    ///
    /// The output HTML is single-file, no external assets — system-aware
    /// dark/light theme via `prefers-color-scheme`, vanilla JS for tab
    /// switching, native `<details>` for collapse. Defaults to writing
    /// `.agentrail/view.html` and opening it; pass `--no-open` to print
    /// the path/URL only, or `--output <path>` to write elsewhere.
    View {
        /// Output HTML path (default: `.agentrail/view.html`)
        #[arg(long)]
        output: Option<String>,
        /// Don't open the browser; print the path/URL instead
        #[arg(long)]
        no_open: bool,
    },
    /// Rename saga / step slugs so two agents' parallel branches don't collide (retroactive)
    ///
    /// Two agents working the same repo on parallel branches each write
    /// into `.agentrail/steps/`. The `NNN-` number is per-branch and will
    /// repeat, so the *slug* is what keeps the lanes apart: give each
    /// agent a prefix (`rtx5060`, `rtx3060`) and every step directory
    /// becomes unique across branches, so a merge lands both lanes side
    /// by side instead of conflicting on the same path.
    ///
    /// Renaming is NOT renumbering. `number`, `status`, `completed_at`,
    /// and `commits` are all preserved, so a completed step's
    /// git-history linkage survives and `agentrail audit` still matches
    /// it. That is why — unlike `insert` and `reorder` — rename is happy
    /// to touch completed steps: already-landed work is exactly the
    /// history a retroactive rename exists to fix.
    ///
    /// CAVEAT: after a merge both lanes' steps coexist with overlapping
    /// numbers (a `003-rtx5060-*` and a `003-rtx3060-*`), which
    /// `status` / `next` will read as ambiguous. Archive each lane's saga
    /// (`agentrail archive`) before or at merge time, or keep the merge
    /// to one active lane.
    #[command(after_long_help = "\
EXAMPLES (safe to run after work has already started):
  agentrail rename prefix rtx5060 --dry-run  # preview, change nothing
  agentrail rename prefix rtx5060            # saga name + every step slug
  git add -A .agentrail/                     # -A: a dir move is a delete + an add
  agentrail rename step 3 rtx5060-tune       # just one step
  agentrail rename saga \"rtx5060 sweep\"      # just the saga name

`001-setup` becomes `001-rtx5060-setup`. Numbers, statuses and recorded
commits are preserved, so completed steps keep their git-history linkage —
this is meant to be run retroactively, mid-saga. Re-run it any time:
already-prefixed steps are skipped.

Archive your lane (`agentrail archive`) before merging. Slug prefixes
de-conflict the step directories, but both branches still have one
saga.toml; archiving makes the merge fully conflict-free.")]
    Rename {
        #[command(subcommand)]
        action: RenameAction,
    },
    /// Manage shared agent briefing — the global instructions clearinghouse
    ///
    /// Renders embedded `agent-instructions/` fragments into a markered
    /// block in CLAUDE.md / AGENTS.md (or the targets configured in
    /// `.agentrail/instruction-profile.toml`), preserving everything outside
    /// the markers. The lock file `.agentrail/instruction-lock.toml` records
    /// the profile name, content hash, and timestamp of the last apply.
    ///
    /// The canonical source lives in `agent-instructions/` at the workspace
    /// root and is bundled into the binary at compile time. To change the
    /// shared rules: edit the fragments, commit, rebuild (e.g. `sw-install`),
    /// and re-run `agentrail instructions apply` in each project.
    ///
    /// PER-REPO CONFIG (.agentrail/instruction-profile.toml, all optional):
    ///
    ///   profile     = "default"                       # name of an embedded profile;
    ///                                                 #   see `instructions list`
    ///   targets     = ["CLAUDE.md", "AGENTS.md"]      # files that receive the
    ///                                                 #   briefing block; defaults
    ///                                                 #   to whichever of those two
    ///                                                 #   already exist
    ///   auto_apply  = false                           # if true, `agentrail next`
    ///                                                 #   rewrites stale blocks
    ///                                                 #   in-place + tells the agent
    ///                                                 #   to re-read CLAUDE.md
    ///   exclude     = ["global/push-discipline.md"]   # fragment paths to drop from
    ///                                                 #   the resolved profile;
    ///                                                 #   unknown entries are
    ///                                                 #   silently ignored so
    ///                                                 #   per-repo configs survive
    ///                                                 #   maintainer-side renames
    ///
    /// The lock-file content_hash, the freshness check, and the diff command
    /// all reflect the post-exclude render, so a repo that intentionally
    /// drops a fragment stays "up to date" without churn.
    ///
    /// `instruction-profile.toml` is user config (like `.gitconfig`).
    /// Hand-edit it freely, or use `agentrail instructions profile *` to
    /// mutate via commands — both are valid. The agentrail-managed files
    /// in `.agentrail/` are `saga.toml` / `step.toml` / trajectory JSONs
    /// (don't hand-edit those).
    Instructions {
        #[command(subcommand)]
        action: InstructionsAction,
    },
    /// Session logs: where they are kept, and moving old ones out of the repository
    ///
    /// `agentrail complete` copies the agent's session log (the Claude
    /// Code JSONL) so it outlives the agent's own retention. The copy is
    /// kept OUTSIDE the repository, in
    /// `~/.agentrail/sessions/<repo-path-key>/` (override the root with
    /// `AGENTRAIL_SESSIONS_DIR`), for two reasons:
    ///
    ///   - Size. A log only grows, so committing it at every step stores
    ///     the whole log again each time; one long session passes
    ///     GitHub's 100 MiB file limit and the push is refused.
    ///   - Privacy. A log quotes every file the agent read and every
    ///     command's output. Committed to a public repository, it
    ///     publishes all of it — licensed files and secrets included.
    ///
    /// Older agentrail versions wrote the logs to `.agentrail/sessions/`,
    /// where the routine `git add .agentrail/` committed them.
    /// `agentrail sessions migrate` fixes such a repository.
    Sessions {
        #[command(subcommand)]
        action: SessionsAction,
    },
    /// Check .agentrail/ for files too large to commit (exit 1 if any)
    ///
    /// Scans `.agentrail/` and `.agentrail-archive/` for files git could
    /// commit (tracked, or untracked and not ignored). Files of 10 MiB or
    /// more are reported as warnings; a file of 95 MiB or more is an
    /// error and the command exits 1, since GitHub rejects 100 MiB and
    /// the saga record is committed at every step. `next`, `status` and
    /// `complete` print the same report.
    ///
    /// As a pre-commit hook (`.git/hooks/pre-commit`):
    ///   agentrail check-size --staged
    CheckSize {
        /// Check only what is staged in the index
        #[arg(long)]
        staged: bool,
    },
    /// Keep session logs in a private shadow store (push, pull, status)
    ///
    /// Session logs live outside the repository, on one machine
    /// (`agentrail sessions path`). The shadow store is where they are
    /// kept and shared privately: a directory, usually a clone of a
    /// PRIVATE git repository.
    ///
    /// `push` writes each log there as `sessions/<id>.jsonl.xz` with a
    /// `sessions/<id>.jsonl.sha256` beside it and, if the directory is a
    /// git repository, commits and pushes. `pull` restores them, checks
    /// each against its hash, and never replaces a local log that is at
    /// least as long. Logs compress about 7x.
    ///
    /// The target is machine-local: `shadow set` stores it beside the
    /// logs, not in `.agentrail/`, so it survives `agentrail archive`
    /// and the private repository's name never lands in a public one.
    /// `AGENTRAIL_SHADOW=<dir>` overrides it. Needs the `xz` program.
    #[command(after_long_help = "\
EXAMPLE:
  gh repo create my-project-agentrail --private --clone   # once
  agentrail shadow set ../my-project-agentrail            # once per machine
  agentrail shadow push                                   # after committing the saga record
  agentrail shadow status                                 # exit 1 if anything is unpushed
  agentrail shadow pull                                   # on another machine

Each step's transcript.md records the SHA-256 of the log as it stood when
the step completed, so a transcript can be matched to its log.")]
    Shadow {
        #[command(subcommand)]
        action: ShadowAction,
    },
    /// Repair recorded commit hashes after git history was rewritten
    ///
    /// Steps record full commit hashes. `git filter-repo`, a rebase
    /// before merge, or a squash merge gives the same work new hashes
    /// and leaves the recorded ones dangling. `remap` rewrites them in
    /// every step.toml, in `.agentrail/` and `.agentrail-archive/`
    /// (and in the header of each step's transcript.md).
    ///
    /// With no mapping it only checks: it lists recorded commits that
    /// are not in this repository and exits 1 if there are any.
    ///
    /// A commit the rewrite dropped (an all-zero new hash in the commit
    /// map) keeps its old hash and is reported. Several old commits
    /// mapping to one new commit collapse to one entry. Re-running is
    /// harmless: once rewritten, the old hashes no longer match.
    #[command(after_long_help = "\
EXAMPLES:
  agentrail remap                                   # check for dangling commits
  agentrail remap .git/filter-repo/commit-map --dry-run
  agentrail remap .git/filter-repo/commit-map       # after git filter-repo
  agentrail remap --from 3f2a91c --to HEAD          # after a squash merge
  agentrail remap --from 3f2a91c --to a1b2c3d --from 77e0d4b --to a1b2c3d
  git add -A .agentrail/ .agentrail-archive/ && git commit -m \"saga: remap commits\"

git filter-repo writes the commit map to .git/filter-repo/commit-map. Keep a
copy before running filter-repo again: each run overwrites it.")]
    Remap {
        /// git filter-repo commit-map file (`old new` hash pairs)
        commit_map: Option<String>,
        /// Old commit hash (7+ hex digits); pair each with a --to
        #[arg(long)]
        from: Vec<String>,
        /// New commit (any git revision in this repository) for the matching --from
        #[arg(long)]
        to: Vec<String>,
        /// Print what would change without writing anything
        #[arg(long)]
        dry_run: bool,
    },
    /// Find steps that share a number, and give each its own again
    ///
    /// Two agents on two branches each number their steps from where the
    /// saga stood, so after a merge two steps can hold the same number
    /// (`045-drives-report` and `045-sudoku-demo`). A number then no longer
    /// names one step, and `insert`/`reorder` only move the collision.
    ///
    /// With no flag this only checks: it lists the shared numbers (and any
    /// unused ones, which are harmless) and exits 1 if steps share a number.
    ///
    /// `--fix` moves each colliding *pending* step after the highest
    /// number, keeping their order. A step that is completed, in progress
    /// or blocked never moves: its number is already history. If the cursor
    /// pointed at a step that moved, it goes to the first open step at or
    /// after its old number.
    ///
    /// When the steps sharing a number are all started or finished, `--fix`
    /// leaves them. `--step STEP` moves the one you name, whatever its
    /// status, to an unused number: `--to N`, or one past the highest. Its
    /// directory, step.toml and transcript header change; its commits,
    /// status and dates do not, so `audit` still matches. Its old number
    /// may still appear in commit messages and summaries.
    ///
    /// Any command that takes a step also accepts its slug or `NNN-slug`,
    /// which names one step even while numbers collide.
    #[command(after_help = "\
EXAMPLES:
  agentrail renumber                   # check (exit 1 if steps share a number)
  agentrail renumber --fix --dry-run   # preview
  agentrail renumber --fix
  agentrail renumber --step 289-trace-parens           # a finished step, to the end
  agentrail renumber --step 289-trace-parens --to 296  # or to an unused number
  git add -A .agentrail/ && git commit -m \"saga: renumber colliding steps\"

  agentrail close 045-drives-report --summary ... --commit REF   # one of two 45s")]
    Renumber {
        /// Move colliding pending steps after the highest number
        #[arg(long)]
        fix: bool,
        /// Move this one step (a slug or NNN-slug), whatever its status
        #[arg(long, conflicts_with = "fix")]
        step: Option<String>,
        /// With --step: the unused number to give it (default: highest + 1)
        #[arg(long, requires = "step")]
        to: Option<u32>,
        /// With --fix or --step: print what would change without writing anything
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum ShadowAction {
    /// Set this repository's shadow store (an existing directory)
    Set {
        /// Directory, or clone of a private git repository
        dir: String,
    },
    /// Forget the shadow store (changes nothing in it)
    Unset,
    /// Compare the local logs with the shadow store (exit 1 if any are unpushed)
    Status,
    /// Compress the logs into the shadow store; commit and push if it is a git repository
    Push {
        /// Commit in the shadow repository but do not `git push`
        #[arg(long)]
        no_git_push: bool,
    },
    /// Restore logs from the shadow store into the local session store
    Pull {
        /// Do not `git pull` the shadow repository first
        #[arg(long)]
        no_git_pull: bool,
    },
}

#[derive(Subcommand)]
enum SessionsAction {
    /// Print the directory this repository's session logs are kept in
    Path,
    /// Move session logs out of the repository and stop tracking them
    ///
    /// Moves every file under `.agentrail/sessions/` and
    /// `.agentrail-archive/*/sessions/` into the session store and, if
    /// git tracks them, stages their removal (`git rm --cached`) for you
    /// to commit. Nothing is deleted without a copy at least as long in
    /// the store. Idempotent. It does not rewrite history: commits
    /// already made still contain the logs.
    Migrate,
    /// Turn the per-step transcript on or off for this saga (default: on)
    ///
    /// `agentrail complete` writes `steps/NNN-slug/transcript.md`: the
    /// user's prompts and the assistant's replies for that step, with no
    /// tool calls, tool results, thinking or metadata, plus the step's
    /// commits, a token count and the SHA-256 of the full log. It is
    /// about 1% of the log's size and is committed with the step.
    ///
    /// It still contains whatever the user typed and the assistant wrote
    /// back, which can quote private material. Turn it off for a saga
    /// where that must not be published; the setting is stored in
    /// saga.toml and applies to this saga only.
    Transcript {
        /// `on` or `off`
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
}

#[derive(Subcommand)]
enum RenameAction {
    /// Apply a lane prefix to the saga name and every step slug (idempotent)
    ///
    /// `agentrail rename prefix rtx5060` turns `003-tune-kernel` into
    /// `003-rtx5060-tune-kernel` and the saga `perf` into `rtx5060-perf`.
    /// Steps that already carry the prefix are skipped, so re-running
    /// after adding new steps only touches the new ones.
    #[command(after_long_help = "\
EXAMPLE (safe to run after work has already started):
  agentrail rename prefix rtx5060 --dry-run  # preview, change nothing
  agentrail rename prefix rtx5060            # apply
  git add -A .agentrail/ && git commit -m \"saga: rename into rtx5060 lane\"

Numbers, statuses and recorded commits are preserved, so this is safe on
steps that are already completed. Idempotent — re-run it whenever you have
added steps. Archive the lane before merging.")]
    Prefix {
        /// Lane prefix, e.g. `rtx5060`. A trailing `-` is optional.
        prefix: String,
        /// Print the plan without touching anything
        #[arg(long)]
        dry_run: bool,
        /// Rename step slugs only; leave the saga name alone
        #[arg(long)]
        skip_saga: bool,
    },
    /// Rename one step's slug
    Step {
        /// Step number
        number: u32,
        /// New slug (ASCII letters, digits, `-`, `_`, `.`)
        new_slug: String,
        /// Print the plan without touching anything
        #[arg(long)]
        dry_run: bool,
    },
    /// Rename the saga itself, leaving step slugs alone
    Saga {
        /// New saga name
        name: String,
    },
}

#[derive(Subcommand)]
enum InstructionsAction {
    /// Show whether each target's briefing block matches the embedded one
    ///
    /// Exits 0 if every target is up to date, 1 otherwise — suitable for
    /// CI gating.
    Status,
    /// Render the embedded briefing into the target files (idempotent)
    ///
    /// There is no `--dry-run` — re-applying the same content is a no-op
    /// by design. Use `agentrail instructions diff` first to preview the
    /// changes; that is the dry-run equivalent.
    Apply,
    /// Show line-level differences between embedded and current blocks
    ///
    /// Exits 0 if every target is up to date, 1 if any differ.
    Diff,
    /// Preview the body that `apply` would render in this repo
    ///
    /// Reads `.agentrail/instruction-profile.toml` if present, honoring
    /// `profile` and `exclude`. Outside a saga directory (or with no
    /// profile config), prints the embedded default profile with no
    /// excludes. This is a saga-aware preview, NOT a snapshot of what is
    /// currently in CLAUDE.md / AGENTS.md — use `diff` for that.
    Show,
    /// List embedded profiles and fragments bundled into this binary
    List,
    /// Manage `.agentrail/instruction-profile.toml` without hand-editing
    ///
    /// All write subcommands create the file (and `.agentrail/`) if
    /// missing. After any change, run `agentrail instructions diff` or
    /// `apply` to see / install the effect.
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    /// Print the current per-repo profile (or the empty defaults)
    Show,
    /// Set the embedded profile name (e.g. "default")
    SetProfile {
        /// Profile name from `instructions list` (currently only "default")
        name: String,
    },
    /// Set the target file list, replacing any existing entries
    ///
    /// Pass relative paths from the repo root, e.g.
    /// `agentrail instructions profile set-targets CLAUDE.md AGENTS.md`.
    /// To restore auto-detection (whichever of CLAUDE.md / AGENTS.md
    /// already exist), pass no arguments.
    SetTargets {
        /// Target file paths (relative to repo root)
        paths: Vec<String>,
    },
    /// Add a fragment path to the exclude list
    ///
    /// Use a path from `instructions list`, e.g.
    /// `agentrail instructions profile add-exclude global/push-discipline.md`.
    AddExclude {
        /// Fragment path (must match an entry in `instructions list`)
        fragment: String,
    },
    /// Remove a fragment path from the exclude list
    RmExclude {
        /// Fragment path previously added with `add-exclude`
        fragment: String,
    },
    /// Toggle auto_apply on or off
    ///
    /// When on, `agentrail next` rewrites a stale briefing block in place
    /// and tells the agent to re-read CLAUDE.md before proceeding. When
    /// off (default), `next` only prints a warning.
    ///
    /// The argument is required — pass `true` or `false`. Running with
    /// no argument is a clap usage error, not a toggle. To inspect the
    /// current value, run `agentrail instructions profile show`.
    AutoApply {
        /// `true` or `false` (required)
        enable: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match dispatch(&cli.saga, cli.command) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::from(1)
        }
    }
}

fn dispatch(saga_path: &std::path::Path, command: Commands) -> agentrail_core::error::Result<u8> {
    match command {
        Commands::Init {
            name,
            plan,
            retroactive,
        } => commands::init::run(saga_path, &name, &plan, retroactive).map(|_| 0),
        Commands::Setup { name, plan, domain } => {
            commands::setup::run(saga_path, &name, &plan, domain.as_deref()).map(|_| 0)
        }
        Commands::Add {
            slug,
            prompt,
            role,
            task_type,
            commits,
        } => commands::add::run(
            saga_path,
            &slug,
            &prompt,
            &role,
            task_type.as_deref(),
            &commits,
        )
        .map(|_| 0),
        Commands::Status => commands::status::run(saga_path).map(|_| 0),
        Commands::Next { strict } => {
            let args = commands::next::NextArgs { strict };
            commands::next::run(saga_path, &args)
        }
        Commands::Begin => commands::begin::run(saga_path).map(|_| 0),
        Commands::Complete {
            summary,
            next_slug,
            next_prompt,
            next_context,
            next_role,
            next_task_type,
            planned,
            done,
            reward,
            actions,
            failure_mode,
        } => {
            let args = commands::complete::CompleteArgs {
                summary: summary.as_deref(),
                next_slug: next_slug.as_deref(),
                next_prompt: next_prompt.as_deref(),
                next_context,
                next_role: &next_role,
                next_task_type: next_task_type.as_deref(),
                planned,
                done,
                reward,
                actions: actions.as_deref(),
                failure_mode: failure_mode.as_deref(),
            };
            commands::complete::run(saga_path, &args).map(|_| 0)
        }
        Commands::Distill { task_type } => commands::distill::run(saga_path, &task_type).map(|_| 0),
        Commands::RunLoop => commands::run_loop::run(saga_path),
        Commands::Plan { update } => commands::plan::run(saga_path, update.as_deref()).map(|_| 0),
        Commands::History => commands::history::run(saga_path).map(|_| 0),
        Commands::Abort { reason } => commands::abort::run(saga_path, reason.as_deref()).map(|_| 0),
        Commands::Insert {
            after,
            slug,
            prompt,
            role,
            task_type,
        } => commands::insert::run(
            saga_path,
            after,
            &slug,
            &prompt,
            &role,
            task_type.as_deref(),
        )
        .map(|_| 0),
        Commands::Reorder { from, to } => commands::reorder::run(saga_path, &from, to).map(|_| 0),
        Commands::Reopen { step } => commands::reopen::run(saga_path, &step).map(|_| 0),
        Commands::Close {
            step,
            summary,
            commits,
            elsewhere,
        } => commands::close::run(
            saga_path,
            &commands::close::CloseArgs {
                step: &step,
                summary: &summary,
                commits: &commits,
                elsewhere: elsewhere.as_deref(),
            },
        )
        .map(|_| 0),
        Commands::Edit { step, prompt } => {
            commands::edit::run(saga_path, &step, &prompt).map(|_| 0)
        }
        Commands::Reserve { step, owner } => {
            commands::reserve::reserve(saga_path, &step, &owner).map(|_| 0)
        }
        Commands::Unreserve { step } => commands::reserve::unreserve(saga_path, &step).map(|_| 0),
        Commands::Archive { reason } => {
            commands::archive::run(saga_path, reason.as_deref()).map(|_| 0)
        }
        Commands::Audit {
            since,
            emit_commands,
        } => {
            let args = commands::audit::AuditArgs {
                since: since.as_deref(),
                emit_commands,
            };
            commands::audit::run(saga_path, &args).map(|_| 0)
        }
        Commands::GenAgentsDoc { output, force } => {
            let args = commands::gen_agents_doc::GenArgs {
                output: output.as_deref(),
                force,
            };
            commands::gen_agents_doc::run(saga_path, &args).map(|_| 0)
        }
        Commands::Snapshot { list } => {
            let args = commands::snapshot::SnapshotArgs { list };
            commands::snapshot::run(saga_path, &args).map(|_| 0)
        }
        Commands::View { output, no_open } => {
            let args = commands::view::ViewArgs {
                output: output.as_deref(),
                no_open,
            };
            commands::view::run(saga_path, &args).map(|_| 0)
        }
        Commands::Rename { action } => {
            let act = match action {
                RenameAction::Prefix {
                    prefix,
                    dry_run,
                    skip_saga,
                } => commands::rename::Action::Prefix {
                    prefix,
                    dry_run,
                    skip_saga,
                },
                RenameAction::Step {
                    number,
                    new_slug,
                    dry_run,
                } => commands::rename::Action::Step {
                    number,
                    new_slug,
                    dry_run,
                },
                RenameAction::Saga { name } => commands::rename::Action::Saga { name },
            };
            commands::rename::run(saga_path, act).map(|_| 0)
        }
        Commands::Instructions { action } => {
            let act = match action {
                InstructionsAction::Status => commands::instructions::Action::Status,
                InstructionsAction::Apply => commands::instructions::Action::Apply,
                InstructionsAction::Diff => commands::instructions::Action::Diff,
                InstructionsAction::Show => commands::instructions::Action::Show,
                InstructionsAction::List => commands::instructions::Action::List,
                InstructionsAction::Profile { action } => {
                    let p = match action {
                        ProfileAction::Show => commands::instructions::ProfileEdit::Show,
                        ProfileAction::SetProfile { name } => {
                            commands::instructions::ProfileEdit::SetProfile(name)
                        }
                        ProfileAction::SetTargets { paths } => {
                            commands::instructions::ProfileEdit::SetTargets(paths)
                        }
                        ProfileAction::AddExclude { fragment } => {
                            commands::instructions::ProfileEdit::AddExclude(fragment)
                        }
                        ProfileAction::RmExclude { fragment } => {
                            commands::instructions::ProfileEdit::RmExclude(fragment)
                        }
                        ProfileAction::AutoApply { enable } => {
                            commands::instructions::ProfileEdit::AutoApply(enable)
                        }
                    };
                    commands::instructions::Action::Profile(p)
                }
            };
            commands::instructions::run(saga_path, act)
        }
        Commands::Sessions { action } => {
            let act = match action {
                SessionsAction::Path => commands::sessions::Action::Path,
                SessionsAction::Migrate => commands::sessions::Action::Migrate,
                SessionsAction::Transcript { state } => {
                    commands::sessions::Action::Transcript(state == "on")
                }
            };
            commands::sessions::run(saga_path, act).map(|_| 0)
        }
        Commands::CheckSize { staged } => commands::check_size::run(saga_path, staged),
        Commands::Shadow { action } => {
            let act = match action {
                ShadowAction::Set { dir } => commands::shadow::Action::Set(dir),
                ShadowAction::Unset => commands::shadow::Action::Unset,
                ShadowAction::Status => commands::shadow::Action::Status,
                ShadowAction::Push { no_git_push } => {
                    commands::shadow::Action::Push { no_git_push }
                }
                ShadowAction::Pull { no_git_pull } => {
                    commands::shadow::Action::Pull { no_git_pull }
                }
            };
            commands::shadow::run(saga_path, act)
        }
        Commands::Remap {
            commit_map,
            from,
            to,
            dry_run,
        } => commands::remap::run(
            saga_path,
            &commands::remap::RemapArgs {
                commit_map: commit_map.as_deref(),
                from: &from,
                to: &to,
                dry_run,
            },
        ),
        Commands::Renumber {
            fix,
            step,
            to,
            dry_run,
        } => commands::renumber::run(
            saga_path,
            &commands::renumber::RenumberArgs {
                fix,
                step: step.as_deref(),
                to,
                dry_run,
            },
        ),
    }
}
