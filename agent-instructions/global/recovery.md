## Recovery: detecting and repairing saga/git drift

The saga is a record of git history. When the two diverge — agent forgets
to commit `.agentrail/`, a step is reverted, files are renamed by hand —
agentrail provides two recovery tools.

### Work done where the cursor never goes

A step finished in another lane, branch or repository stays `pending`
here, and once the cursor has passed it nothing brings the cursor back
(`agentrail status` lists such steps as **stranded**). Correct the record
with commands, never by hand-editing step.toml or by `reopen`-ing a
neighbor (that rewrites the neighbor's history):

```bash
agentrail close N --summary "..." --commit REF        # done in this repo
agentrail close N --summary "..." --elsewhere WHERE   # done elsewhere
agentrail edit N --prompt "..."          # a step not yet done, plan changed
agentrail reserve N --for OWNER          # someone else's: the cursor skips it
agentrail unreserve N                    # take it back
```

Reserve a step when you hand it off, before work starts, so it is never
stranded; `close` it when the owner reports it done.

### `agentrail audit`

Compares first-parent git history against saga steps and reports gaps.
Default output is a markdown report; `--emit-commands` prints a shell
script of `agentrail add` lines pre-seeded from commit subjects:

```bash
agentrail audit                    # human-readable report
agentrail audit --emit-commands    # draft script (review before running)
agentrail audit --since HEAD~50    # limit scope
```

The emitted script is a draft — slugs and prompts come from commit
subjects and usually need rewording. Review and edit before executing.

### `agentrail remap` (after a history rewrite)

Steps record full commit hashes. `git filter-repo`, a rebase before merge
or a squash merge gives the same work new hashes and leaves the recorded
ones dangling. Repair them with a command, never by editing step.toml:

```bash
agentrail remap                                # list dangling commits (exit 1 if any)
agentrail remap .git/filter-repo/commit-map    # after git filter-repo
agentrail remap --from OLD_HASH --to NEW_REF   # after a squash or rebase
```

It rewrites active and archived steps; `--dry-run` previews. Rewriting
history itself is the user's decision, not yours: never run filter-repo
or force-push on your own initiative.

### `agentrail renumber` (two steps with the same number)

Two lanes merged into one saga can leave two steps holding one number
(`045-drives-report` and `045-sudoku-demo`). `status` and `next` report
it as "Shared numbers". A bare number is then refused as ambiguous, and
`insert`/`reorder` would only move the collision.

```bash
agentrail renumber                   # list shared numbers (exit 1 if any)
agentrail renumber --fix --dry-run   # preview
agentrail renumber --fix             # move the colliding pending steps to the end
agentrail renumber --step NNN-slug   # move one named step, even a finished one
```

`--fix` moves pending steps only; a completed, in-progress or blocked
step keeps its number. When every step sharing a number is finished,
`--step NNN-slug [--to N]` moves the one you name to an unused number
(default: after the highest); move the later of the two, and say so in
your summary. `reorder` is refused only when the move touches a shared
number. Wherever a command takes a step, a slug or
`NNN-slug` works as well as a number and names exactly one step:
`agentrail close 045-drives-report --summary ... --commit REF`.

### `agentrail snapshot` (belt-and-suspenders)

Captures `.agentrail/` (and `.agentrail-archive/` if present) into a real
git commit under `refs/agentrail/snapshots/<timestamp>`. The blobs are
reachable, survive `git gc`, and can be restored with a normal git
command:

```bash
agentrail snapshot                 # take a snapshot now
agentrail snapshot --list          # list existing refs
git restore --source=<ref> -- .agentrail .agentrail-archive
```

Run a snapshot before risky agent operations or after creating files
you haven't yet staged. It does NOT replace normal git tracking — it is
a safety net for what is not yet committed.
