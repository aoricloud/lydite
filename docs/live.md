# `lydite status --live`

While a launch runs, Lydite writes where it stands in `direct.json`, in its [state
folder](https://github.com/aoricloud/lydite#a-profile). `lydite status --live` reads that file, without reading the thread,
the journal of Lydite. Version 0.5.3 does not have it. A hand is a coding agent; a wave, the hands that work together.

```
$ lydite status --live
2 hands at work
  main-1798581600000_4242_0-1 parser, attempt 1: at work, for 9 min
  main-1798581600000_4242_0-2 docs, attempt 1: at work, for 9 min
The launch started 14 min ago.
```

It is a hint, not a proof. Lydite decides nothing from this file, does not seal it, and keeps nothing of it: what a launch
did is in the thread, which `lydite status` reads. If the file cannot be written, Lydite says so on stderr, once until a
write works again, tries to remove or empty the old one, and the launch goes on.

## Is a launch running?

The file alone does not say. A launch holds the state folder while it runs, and removes the file when it ends; a launch
that is killed leaves it behind. `lydite status --live` checks both:

| A launch holds the folder | `direct.json` | What it says | Exit |
|---|---|---|---|
| yes | read | where the launch stands | 0 |
| yes | missing or unreadable | a launch is running, but where it stands is not known | 1 |
| no | there | no launch is running, and the file is stale; what it holds is not shown | 1 |
| no | missing | no launch is running | 1 |

It exits 2 when it refuses, like every command: for example, when it cannot tell whether the folder is held.

A program that reads the file itself must check too: `running` in `lydite status --json` says whether a launch holds the
folder. An old file can still pass for a live one:

- for an instant, when a launch has just taken the folder, or just after one was killed;
- while Lydite 0.5.3 or earlier runs in a folder where a killed launch left the file: it does not know this file;
- when another program locks the file so that Lydite can neither replace, remove nor empty it.

A launch takes the folder after its first checks. Until then, `lydite status --live` does not see it, and says that no
launch is running. `lydite rehearse` does not hold the folder, and does not write this file.

## The file

One JSON object, on one line, replaced in one step each time something changes: a reader never sees half of it. On
Windows, open it with delete sharing (`FILE_SHARE_DELETE`), or close it at once: Lydite retries for about 0.2 s, then gives
up on that write. There, a read can also fail for an instant while the file is replaced: read it again.

```
{"schema":1,"started":"2026-12-29T22:00:00.000Z","written":"2026-12-29T22:12:04.512Z","step":"merge","since":"2026-12-29T22:12:04.512Z","kind":"plan","wave":"1798581600000_4242_0","merging":"main-1798581600000_4242_0-1","hands":[{"name":"main-1798581600000_4242_0-2","id":"docs","attempt":1,"stage":"working","since":"2026-12-29T22:05:00.020Z"}]}
```

Every key is always there. An instant is in UTC, on the clock of the machine that runs the launch.

| Key | Value | Meaning |
|---|---|---|
| `schema` | 1 | the version of this format |
| `started` | instant | when the launch took the state folder |
| `written` | instant | when this file was written |
| `step` | text | what the launch is doing, see below |
| `since` | instant | when that step began; `hands` begins again after each `merge` |
| `kind` | text or `null` | the kind of the wave: `plan`, `copies`, `split`, `review`, `correction` or `ci_retry`, as in [status-json.md](status-json.md#a-wave); `null` outside a wave: before the first one, between two, and during `publishing` and `ci` |
| `wave` | text or `null` | the id of the wave, once it is in the thread; `null` outside a wave |
| `merging` | text or `null` | during `merge`, the `name` of the hand whose work is merged |
| `hands` | list | the hands of the wave that have started and whose result Lydite has not read yet. One that outlives its lease stays until it answers, although its task is refused |

A hand:

| Key | Value | Meaning |
|---|---|---|
| `name` | text | `main-<wave>-<number>`, the `name` of its task in `lydite status --json` |
| `id` | text or `null` | the id of its task in the plan; `null` in a wave without a plan, and in the wave of a plan that `--split` runs at once, since a hand wrote it |
| `attempt` | integer | 1, 2 or 3 |
| `stage` | text | what the hand is doing, see below |
| `since` | instant | when that stage began |

The steps:

| Step | Meaning |
|---|---|
| `preparing` | Lydite gets a wave ready, or wraps up after one |
| `base_proof` | it plays the proof on the commit the wave starts from, before any hand; with `--split`, once before the split too |
| `hands` | the hands of the wave work |
| `merge` | it checks and merges the work of a task, then replays the proofs; the other hands go on |
| `publishing` | it pushes the branch, opens the pull request or tidies up |
| `ci` | it waits for the CI of the pull request |

The stages of a hand:

| Stage | Meaning |
|---|---|
| `working` | the hand works |
| `proof` | Lydite runs the plan's formatting command, if there is one, then the proof of the task |
| `red_first` | Lydite plays that proof on the commit the hand started from, with only the test files added: it must fail there |
| `paused` | an outage of the API cut the attempt before; this one waits before it starts |
| `done` | it has finished, and waits for Lydite to read its result |

The file holds no command, no instruction and no path, and nothing that a hand of this launch wrote.

## What may change

As long as `schema` is 1, no key goes away, or changes its name, its type or its meaning. A new key or a new word may come
without notice: let a key you do not know pass, and show an unknown word as it is. The text that `lydite status --live`
prints may change at any time.
