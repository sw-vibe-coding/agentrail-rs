# User Guide

This guide covers how to use AgentRail to manage AI agent workflows,
from initial setup through dogfooding on real projects.

## Installation

```bash
# Build from source (release mode)
cargo build --release

# Install via sw-install
sw-install -p /path/to/agentrail-rs

# Verify
agentrail --version
```

## Core Concepts

**Saga**: a persistent, append-only record of a multi-step project.
Lives in `.agentrail/` inside your project directory.

**Step**: a discrete unit of work within a saga. Steps have roles
(Production, Deterministic, Validation, Meta, Legacy), statuses
(Pending, InProgress, Completed, Blocked), and optional task types.

**Skill**: a strategic workflow document for a task category. Describes
procedure, success patterns, and known failure modes. Loaded from
`.agentrail/skills/` or from a domain repo.

**Trajectory**: a per-run record (state, action, result, reward) stored
per task type. Injected into agent prompts by `agentrail next` so
agents learn from past successes.

**Domain repo**: a separate repository containing skills, executors,
and validators for a specific domain (e.g., coding, media production).

## Setting Up a New Project

### 1. Initialize the saga

```bash
cd ~/my-project
agentrail init --name my-project --plan "Build feature X. Phase 1: scaffold. Phase 2: implement. Phase 3: test."
```

This creates `.agentrail/` with `saga.toml`, `plan.md`, and empty
`steps/` and `trajectories/` directories. Session logs are kept outside the
repository, in `~/.agentrail/sessions/<repo-key>/`. For a repository whose history
already holds logs, see [Moving a repository off in-repo session logs](migrating-session-logs.md).

### 2. Register a domain (optional)

If you have a domain repo with skills, create `.agentrail/domains.toml`:

```toml
[[domain]]
name = "coding"
path = "/path/to/agentrail-domain-coding"
```

### 3. Create the first step

```bash
agentrail complete --summary "Project initialized" \
  --next-slug scaffold \
  --next-prompt "Set up the project structure, create initial files" \
  --next-role production \
  --next-task-type rust-project-init
```

### 4. Plan ahead with --planned

```bash
agentrail complete --summary "Initialized" \
  --next-slug scaffold \
  --next-prompt "Set up project structure" \
  --planned "implement: Build the core logic" \
  --planned "test: Write integration tests" \
  --planned "docs: Write documentation"
```

This creates step 1 (scaffold) plus placeholder steps 2-4. When step 1
completes, `agentrail complete` automatically advances to the existing
step 2 instead of creating a duplicate.

### 5. Add CLAUDE.md to your project

Create a `CLAUDE.md` in your project root with the AgentRail session
protocol. This tells Claude Code to follow the workflow automatically.

```markdown
## CRITICAL: AgentRail Session Protocol (MUST follow exactly)

### 1. START (do this FIRST, before anything else)
agentrail next

### 2. BEGIN (immediately after reading the next output)
agentrail begin

### 3. WORK (do what the step prompt says)
Do NOT ask "want me to proceed?". The step prompt IS your instruction.

### 4. COMMIT (after the work is done)
Commit your code changes with git.

### 5. COMPLETE (LAST thing, after committing)
agentrail complete --summary "what you accomplished" \
  --reward 1 --actions "tools and approach used"

### 6. STOP (after complete, DO NOT continue working)
Do NOT make further code changes after complete.
Any changes after complete are untracked.
```

## Running a Session

### Starting Claude Code

```bash
cd ~/my-project
claude "go"
```

The positional argument `"go"` starts an interactive session with "go"
as the initial message. Claude reads CLAUDE.md, follows the protocol,
and executes the current step.

### What the agent does

1. Runs `agentrail next` -- sees plan, steps, prompt, skills, trajectories
2. Runs `agentrail begin` -- marks step as in-progress
3. Does the work described in the prompt
4. Commits code with git
5. Runs `agentrail complete` -- records trajectory, advances to next step
6. Stops (does not continue working)

### Multiple projects in parallel

Open separate terminals for each project:

```bash
# Terminal 1
cd ~/project-a && claude "go"

# Terminal 2
cd ~/project-b && claude "go"

# Terminal 3
cd ~/project-c && claude "go"
```

Each project has its own `.agentrail/` saga. They share the same domain
repo for skills.

## Recording Trajectories

### Successful completion

```bash
agentrail complete --summary "Implemented the parser" \
  --reward 1 \
  --actions "wrote recursive descent parser, used nom crate"
```

### Failed step

```bash
agentrail complete --summary "Parser failed on nested expressions" \
  --reward -1 \
  --actions "attempted recursive descent" \
  --failure-mode "stack_overflow"
```

### Trajectory defaults

- `--reward` defaults to `+1` when a step has a `task_type`
- `--actions` defaults to the summary text if not specified
- Trajectories are only recorded for steps that have a `task_type`

## Distilling Skills

After accumulating trajectories, distill them into a skill document:

```bash
agentrail distill tts
```

This analyzes all trajectories for the `tts` task type:
- Groups by success/failure
- Extracts common action patterns from successes
- Counts failure modes from failures
- Creates or updates `.agentrail/skills/tts.toml`

The next time `agentrail next` runs for a step with `task_type = "tts"`,
the distilled skill is injected into the prompt.

## After a Saga Completes

When all steps are done and the saga is marked complete, you have
several options for continued work:

### Option A: Start a new saga (recommended for multi-step work)

```bash
agentrail init --name "v2-features" --plan "Bug fixes and new features for v2"
agentrail complete --summary "Starting v2" \
  --next-slug fix-parser \
  --next-prompt "Fix the nested expression bug"
```

This gives you full trajectory tracking, skill injection, and structured
handoffs for the new work.

### Option B: Work directly (for quick one-off fixes)

For a single bug fix or small change, just open Claude Code normally
without the agentrail workflow:

```bash
cd ~/my-project
claude "fix the off-by-one error in parser.c line 42"
```

No saga overhead for trivial changes.

### Option C: Add steps with `agentrail add`

```bash
agentrail add --slug fix-bug-123 \
  --prompt "Fix the parser bug"
```

This adds a step and auto-advances if the current step is done. Works
on completed sagas too (reopens them). No need to manually edit
saga.toml.

### Option D: Maintenance mode (ongoing)

For open-ended work (bug fixes, features, improvements), use
maintenance mode. See `docs/maintenance-mode.md`.

```bash
# Just tell Claude what to do
claude "fix the login timeout bug in auth.rs"
```

The agent creates the step itself via `agentrail add`, does the work,
completes, and stops. No pre-planning needed.

## Adding Steps Ad-Hoc

The `agentrail add` command adds steps without going through `complete`:

```bash
# Add a single task
agentrail add --slug fix-css --prompt "Fix mobile layout breakpoint"

# Add with task type for skill injection
agentrail add --slug refactor-api \
  --prompt "Refactor API to async" \
  --task-type rust-clippy-fix

# Batch add, then process one at a time
agentrail add --slug task-1 --prompt "First thing"
agentrail add --slug task-2 --prompt "Second thing"
claude "go"   # does task-1
claude "go"   # does task-2
```

## Auto-Executing Deterministic Steps

For steps that don't need agent involvement (build scripts, file
transforms, validation checks), use `run-loop`:

```bash
agentrail run-loop
```

This walks through pending steps:
- **Deterministic** steps: executes the job spec via domain executor
- **Validation** steps: runs validators from the domain repo
- **Production/Meta** steps: pauses and tells you to run `agentrail next`

Trajectories are recorded automatically on success (+1) or failure (-1).

### Setting up deterministic steps

Steps need a `job_spec` in their `step.toml` and a registered domain
with a matching executor. See `docs/domain-repos.md` for the executor
interface.

## Command Reference

| Command | Purpose |
|---------|---------|
| `agentrail setup --name <n> --plan <p> [--domain <d>]` | Bootstrap: saga + CLAUDE.md + domain |
| `agentrail init --name <name> --plan <text>` | Create a new saga |
| `agentrail add --slug <s> --prompt <p> [--task-type <t>]` | Add a step (maintenance mode / ad-hoc) |
| `agentrail next` | Show current step with skills and trajectories |
| `agentrail begin` | Mark current step as in-progress |
| `agentrail complete --summary <text> [flags]` | Complete step, record trajectory, advance |
| `agentrail status` | Show saga state at a glance |
| `agentrail plan [--update <text>]` | View or update the saga plan |
| `agentrail history` | Show all step summaries |
| `agentrail distill <task_type>` | Generate skill doc from trajectories |
| `agentrail run-loop` | Auto-execute deterministic steps |
| `agentrail abort [--reason <text>]` | Mark current step as blocked |
| `agentrail insert --after <N> --slug <s> --prompt <p>` | Insert a new step at position N+1 |
| `agentrail reorder <N> --to <M>` | Move a pending/in-progress step to position M |
| `agentrail reopen <N>` | Reopen a completed or blocked step |
| `agentrail close <N> --summary <s> (--commit <ref> \| --elsewhere <where>)` | Close a step done elsewhere, out of order |
| `agentrail edit <N> --prompt <p>` | Correct the prompt of a step not yet done |
| `agentrail reserve <N> --for <owner>` | Reserve a step for another lane, branch or repository |
| `agentrail unreserve <N>` | Take a reserved step back |
| `agentrail renumber [--fix | --step <S> [--to <N>]] [--dry-run]` | List steps that share a number; `--fix` moves the pending ones to the end; `--step` moves one named step of any status |
| `agentrail remap [<commit-map>] [--from OLD --to NEW]` | Repair recorded commit hashes after a history rewrite |
| `agentrail --version` | Show version and build info |

### Complete flags

| Flag | Purpose |
|------|---------|
| `--summary <text>` | What was accomplished |
| `--next-slug <slug>` | Slug for the next step |
| `--next-prompt <text>` | Instructions for the next step |
| `--next-role <role>` | Role: production, deterministic, validation, meta |
| `--next-task-type <type>` | Task type for skill/trajectory lookup |
| `--next-context <files>` | Comma-separated context file paths |
| `--planned <"slug: desc">` | Planned future step (repeatable) |
| `--reward <-1\|0\|1>` | Trajectory reward (default: +1) |
| `--actions <text>` | Actions taken (default: summary) |
| `--failure-mode <id>` | Failure mode identifier |
| `--done` | Mark saga as complete |

## Handling Surprises Mid-Saga

Sometimes an unplanned task appears — another agent reports a bug, a
regression turns up during testing, or the current step uncovers work
that has to happen first. Three commands let you adjust the saga
without abandoning it:

### `agentrail insert --after <N>`

Slot a new pending step in at position N+1. Every pending/in-progress
step with a higher number shifts up by one (both `step.toml` `number`
and the `NNN-slug` directory name are updated).

**Cursor preemption.** If the new step lands at or before the current
cursor, the cursor jumps to the new step and the previously focused
step is pushed to `current_step + 1`. Running `agentrail next` after
the insert surfaces the blocker, not the step it interrupted. If the
new step lands behind the cursor, the cursor is unchanged and the new
step is queued as future work.

```bash
# Found a blocker before the current step. Insert ahead and take focus.
agentrail insert --after 1 --slug hotfix-crash \
  --prompt "Reproduce and fix the crash from issue #42"
# agentrail next now points at hotfix-crash.
```

**Completed steps never shift.** The operation refuses if any step in
the affected range is already `Completed`, because those steps anchor
git-tracked history.

### `agentrail reorder <N> --to <M>`

Renumber an existing pending/in-progress step to a new position.
Intervening steps shift by one in the opposite direction. Completed
steps in the swept range cause the move to be rejected.

**Cursor preemption.** If the moved step was behind the cursor
(`N > current_step`) and lands at or ahead of the cursor's new slot,
focus follows the moved step — same "promote a blocker" feel as
`insert`. Otherwise the cursor tracks its own step by identity.

```bash
# Decided step 5 should actually go earlier.
agentrail reorder 5 --to 3
```

### `agentrail reopen <N>`

Transition a completed or blocked step back to `in-progress`, clear
`completed_at`, and move the cursor to it. The step's `commits` array
is preserved so the git-history linkage from the original completion
stays intact — new work after reopen should be committed on top of
those commits.

```bash
# A bug was reported against the work from step 3.
agentrail reopen 3
# ... fix it, git commit ...
agentrail complete --summary "Followup fix for reported regression"
```

If the saga was already `Completed`, reopen flips it back to `Active`.

## Correcting the Record

The saga records what was done; sometimes the work happens somewhere
the cursor never goes. A step is finished in another lane's saga, in a
sibling repository, or by another agent, and its record here stays
`pending`. Once the cursor has passed it, nothing brings the cursor back:
`reorder` refuses to move it across completed steps, and `reopen` on a
neighbor plus `complete` rewrites that neighbor's `completed_at` and
credits HEAD with work it did not do. Three commands correct the record
instead, and one rule keeps it from going wrong.

### `agentrail close <N> --summary <s> --commit <ref> | --elsewhere <where>`

Mark a pending, in-progress or blocked step completed out of order.
Say where the work is: `--commit` (repeatable) for commits in this
repository, resolved to full SHAs as `add --commit` does, and/or
`--elsewhere` for anything else (`X_eTaL-libraries@0f82f93`,
`lane readable, PR #131`), stored as `done_elsewhere` in step.toml.
Neither given is an error. HEAD is never recorded on its own and no
other step is touched; if the closed step is the current one, the cursor
moves to the next open step.

```bash
# Steps 101-104 were done in the libraries repository.
agentrail close 101 --summary "Done in X_eTaL-libraries" \
  --elsewhere "X_eTaL-libraries@0f82f93"
```

### `agentrail edit <N> --prompt <p>`

Replace the prompt (and the description `status` shows) of a step that
is not completed: the plan changed after the step was written. A
completed step's prompt is history and is refused.

### `agentrail reserve <N> --for <owner>` and `agentrail unreserve <N>`

Hand a step to someone else before they start, so it is never
stranded: the cursor skips a reserved step, `complete` never lands on
it, and `status` shows it as `[r]` with its owner. When the owner
reports it done, `close` it (closing ends the reservation).

```bash
agentrail reserve 111 --for "cloud agent, PR to follow"
# ... later, after merging their PR:
agentrail close 111 --summary "Code strings" --commit <merge-sha>
```

### The cursor never lands on finished work

`complete` advances to the next *open* step (not completed, not
reserved), skipping any finished or reserved ones in between, instead
of blindly to N+1; with no open step left it creates the next step
after the highest number. And `status` and `next` list **stranded**
steps (pending, unreserved, behind the cursor) with the three ways to
resolve each.

### Two steps with the same number: `agentrail renumber`

Two agents on two branches each number their steps from where the saga
stood. After the branches merge, two steps can hold one number:
`045-drives-report` and `045-sudoku-demo`. The directories do not
collide, but a number no longer names one step, and `insert` and
`reorder` shift every step in between, so they only move the collision.
`status` and `next` report it under "Shared numbers".

```bash
agentrail renumber                   # list shared numbers; exit 1 if any
agentrail renumber --fix --dry-run   # preview
agentrail renumber --fix             # give each colliding pending step its own number
git add -A .agentrail/ && git commit -m "saga: renumber colliding steps"
```

`--fix` moves each colliding **pending** step after the highest number,
keeping their order. A step that is completed, in progress or blocked
never moves, because its number is already history; if two such steps
share a number they are listed as kept and the command exits 1. If the
cursor pointed at a step that moved, it goes to the first open step at
or after its old number, so nothing in between is stranded.

When every step sharing a number is finished, `--fix` has nothing it may
move. Name the one to move:

```bash
agentrail renumber --step 289-xtln-in-memory --dry-run   # preview
agentrail renumber --step 289-xtln-in-memory             # to one past the highest number
agentrail renumber --step 289-xtln-in-memory --to 296    # or to an unused number you choose
```

`--step` works on a step of any status. The directory, `step.toml` and
the transcript header take the new number; `commits`, `status` and the
dates are untouched, so `agentrail audit` still matches. The old number
may still appear in commit messages and summaries written earlier. It
exits 1 while other numbers are still shared, and lists them.

### Naming a step by slug

`close`, `edit`, `reserve`, `unreserve`, `reopen` and `reorder` take a
step as a number (`45`), a slug (`sudoku-demo`) or a directory name
(`045-sudoku-demo`). While two steps share a number, the bare number is
refused with both names, and the slug or directory name picks one:

```bash
agentrail close 045-drives-report --summary "Drives report" --commit 5a93fae
```

`reorder` is refused when the move starts at, ends at or crosses a
shared number; a shared number elsewhere does not block it.

## Tips

- **Always use --planned** when creating the first step. Pre-planned
  steps prevent duplicates when the agent completes and advances.

- **Use task types** for any step that will recur across projects.
  This is what enables skill injection and trajectory learning.

- **Distill periodically** after accumulating 5+ trajectories for a
  task type. The distilled skill captures what works and what doesn't.

- **One step per session**. The agent should do one step, commit,
  complete, and stop. Start a new session for the next step.

- **Domain repos are shareable**. Create one domain repo per knowledge
  area and register it in multiple projects.

## Troubleshooting

### Agent doesn't run agentrail next

Make sure CLAUDE.md is in the project root with the protocol section
marked as CRITICAL/MUST. Claude Code reads CLAUDE.md at session start.

### Agent keeps working after complete

The `complete` command now prints a STOP message. Also ensure CLAUDE.md
has step 6 (STOP) in the protocol.

### Duplicate steps created

Fixed in the current version. `complete` now checks for existing planned
steps at the next number and advances to them instead of creating
duplicates.

### Skills not showing in next output

Check that:
1. The step has a `task_type` set
2. Either a local skill exists at `.agentrail/skills/{type}.toml`
   or a domain repo is registered in `.agentrail/domains.toml`
   with a matching skill file
