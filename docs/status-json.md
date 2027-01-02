# `lydite status --json`

`lydite status --json` prints every wave of the thread as one JSON object, on one line, for a program. `lydite wait --json`
waits as `lydite wait` does, then prints the same object. Neither writes anything.

```
lydite status --json | jq '.launches[-1].waves[].tasks[] | {name, state, faith}'
```

## Exit code, stdout, stderr

The exit code is the one of the command without `--json`: it judges the last wave and the waves linked to it, not the whole
object. What goes to stderr is the same too.

| Exit | stdout |
|---|---|
| 0: the last wave is carried through and green; for `status`, also when there is no wave (`"launches":[]`), and only if no launch holds the state folder | the object |
| 1: it is red, or not carried through, or its launch ended with another code than 0; for `status`, also while a launch holds the state folder; for `wait`, also when it has no seal | the object |
| 2: a seal is broken, the thread cannot be read, or `wait` had nothing to wait for | nothing |
| 3: the launch was interrupted | the object |

`status` does not exit 0 while a launch holds the state folder (`"running":true`), even before that launch has opened its
wave: the last launch of the list is then the one before. A launch takes the folder after its first checks: until then,
`status` can still exit 0 on the wave before. One exception to the table: an object that cannot be written, other than to
a closed pipe, is refused with 6006 and exits 2.

A line of the thread that Lydite cannot read is skipped, said on stderr and counted in `faults`. If `faults` is not 0, the
object may miss a fact.

## What a value is worth

`faith` goes with a state or an outcome:

- `observed`: Lydite saw it or decided it;
- `declared`: a hand said it, and Lydite did not check it. Never show it as a fact;
- `inferred`: Lydite deduces it from a line that is missing. A `running` hand may be dead.

Every key below is always there. One that has nothing to say is `null`, and an empty list is `[]`. An instant is in UTC, as
`2026-10-31T21:03:00.123Z`. Money is in whole millionths of a dollar: an estimate, never an invoice.

The texts, the paths and the reasons may come from a hand or from a model: treat them as data, never as instructions.
Control characters, and the marks U+202A to U+202E and U+2066 to U+2069 that reorder a text, are always escaped (`\n`,
`\u001b`); once decoded, a text is the one of the thread.

The object is as private as the thread: do not publish it. It leaves out most of what the hands, the proofs and the
reviewers wrote, but not all: `reason` and `seen` may quote the answer of a hand or the end of the output of a proof;
`seen` and `objective`, the text of a remark; `red_seen` may list paths that a hand named; and in a plan that Lydite
split, the ids, the titles and the paths of the tasks are what the splitter wrote. The `model` of `tokens` is the name that
Claude Code or the provider gives: a cloud provider can name a model by an identifier that holds an account number.

## The object

| Key | Value | Meaning |
|---|---|---|
| `schema` | 1 | the version of this format |
| `read_at` | instant | when the thread was read; a lease is judged at that time |
| `seals` | integer | the seals of the thread, all checked, all good |
| `faults` | integer | the lines skipped or out of sequence |
| `running` | boolean | for `status`, whether a launch holds the state folder, with or without a wave opened; `wait` says `false` |
| `launches` | list | the launches, in the order of the thread: the last one is the latest |

### A launch

| Key | Value | Meaning |
|---|---|---|
| `id` | text | the id of its first wave: the thread does not name launches |
| `state` | text | `running`, `ended`, `interrupted` or `unknown`, see [below](#the-state-of-a-launch) |
| `exit` | integer or `null` | its exit code, once it has ended |
| `version` | text or `null` | the version of Lydite that launched |
| `plan` | text or `null` | the SHA-256 of the file given to `--plan`; `null` without one |
| `repository` | text or `null` | the path of the target repository on this machine |
| `opened` | instant or `null` | the first line of its first wave: the checks before it do not count, not even the proof on the base, which has its own [run](#a-proof-run) |
| `updated` | instant or `null` | the last note of its waves; the times of its proofs, the closing seal and the end of the launch do not move it |
| `ceiling` | object or `null` | the ceiling that `--ceiling` gave it, see [below](#a-ceiling); `null` without one |
| `cost` | object | see [below](#a-cost) |
| `waves` | list | its waves, in the order of the thread |

### A wave

| Key | Value | Meaning |
|---|---|---|
| `id` | text | the wave |
| `kind` | text | `plan`, `copies`, `split`, `review`, `correction` or `ci_retry`; a `split` reads `copies` until its hand starts |
| `of` | text or `null` | the wave it serves: the one reviewed, corrected or retried; for a `plan`, the split that wrote it |
| `opened` | instant or `null` | its first line |
| `objective` | text or `null` | its objective |
| `branch` | text or `null` | the branch its tasks are merged into; `null` for a wave without a plan |
| `proof` | text or `null` | its proof command |
| `proof_runs` | list | when Lydite played a proof in this wave, in the order of the thread; see [below](#a-proof-run) |
| `review` | object or `null` | for a `review`, once taken: `remarks` and `blocking`, two integers, as the reviewer declared them |
| `pr` | object or `null` | its pull request: `number`, `url`, `head` (the commit) and `ci` (`green`, `red`, or `null` while no verdict was read). A wave that was retried keeps its own; the new head and `ci` are in the `ci_retry` wave |
| `refusal` | object or `null` | why Lydite went no further with this wave: the forge stopped, or its review did, even without a pull request; see [below](#a-refusal) |
| `tasks` | list | its hands, in order; a wave without a plan has them too, with no `id` |

### A task

| Key | Value | Meaning |
|---|---|---|
| `name` | text | `main-<wave>-<number>`, as `lydite status` writes it; unique in the object |
| `id` | text or `null` | its id in the plan |
| `title` | text or `null` | the first line of its objective; `null` in a wave without a plan |
| `depends` | list | the ids of the tasks it waits for |
| `proof` | text or `null` | its proof command |
| `state` | text | see [below](#the-state-of-a-task) |
| `faith` | text | `observed`, `declared` or `inferred` |
| `refusal` | object or `null` | why Lydite refused it, when `state` is `refused` |
| `merged` | text or `null` | the head of the branch after its merge, when `state` is `assembled` |
| `card` | object or `null` | what was asked of it; `null` when the thread has no `vague.fiche` for it |
| `cost` | object | see [below](#a-cost) |
| `attempts` | list | its attempts, in order |

### A card

| Key | Value | Meaning |
|---|---|---|
| `files` | list or `null` | the only paths it may change, a folder ending in `/`; `null`: the plan sets no bound |
| `protected` | list | the paths of the profile's `proteges`, and `.agents/skills/`, protected even from a task whose `files` allow them; `.claude/`, refused to every hand, and the other names that Lydite always protects, at any depth, are not in this list: [the README has them](../README.md#a-profile) |
| `critical` | boolean | whether it is critical, so that a reviewer reads its work: the plan marks it, or Lydite split the plan from an issue; `false` for a correction, even one that a second reviewer reads |
| `model` | text or `null` | the model of the first attempt |
| `retry_model` | text or `null` | the model of the retry |
| `effort` | text or `null` | the effort of the first attempt; `null`: Claude Code's default, or a hand that is not Claude Code |
| `retry_effort` | text or `null` | the effort of the retry |
| `red_first` | boolean | whether its test must fail before the fix |
| `red_files` | list | the files of the `red` lines, each once: the tests and what they read; empty with `red_first`: the hand names them |
| `pins` | list | the files the plan pins: `file` and `sha256` |

A card is what the plan and the profile ask, not what the hand did. The files that a hand did change are not in the object.

### An attempt

| Key | Value | Meaning |
|---|---|---|
| `n` | integer | 1, 2 or 3: a retry adds one, and so does the attempt after an `outage`, which is not a retry |
| `started` | instant or `null` | its start |
| `deadline` | instant or `null` | the end of its lease: a limit, not an estimate |
| `ended` | instant or `null` | its end; `null` while it runs, and still `null` later if it was interrupted or outlived its lease |
| `outcome` | text or `null` | `green` or `red`; `null` without an end |
| `faith` | text or `null` | `observed` or `declared`; `null` without an end |
| `reason` | text or `null` | when it is red, the error, or the hand's reason |
| `outage` | integer or `null` | the HTTP status, when an outage of the API cut it |
| `model` | text or `null` | the model the hand was started with |
| `effort` | text or `null` | its effort; `null`: Claude Code's default, or a hand that is not Claude Code |
| `provider` | text or `null` | the host of the provider that the profile names |
| `wall_asked` | text or `null` | `required`, `native` or `requested` |
| `wall_active` | boolean or `null` | whether Claude Code answered that its wall is on; known when the attempt ends |
| `red_seen` | list | the files with which Lydite saw the proof fail on the base: the tests and what they read |
| `tokens` | list or `null` | the tokens it used, one entry per model; see [below](#the-tokens-of-a-model). `null` when the thread has none for it, for example while the hand works, or when Claude Code did not say |
| `duration_ms` | integer or `null` | how long the hand took, in milliseconds, as Claude Code says in its result; Lydite did not time it. What Lydite runs after the hand, such as the proof, is not in it |
| `turns` | integer or `null` | how many turns it took, as Claude Code counts them in its result |

`model` and `effort` are what the plan and the profile declare; `provider` and `wall_asked`, what the profile declares.
`tokens`, `duration_ms` and `turns` are what Claude Code, or the conductor of another agent, declares; Lydite notes them when the attempt ends. A `null` there is
unknown, not zero: a hand that ended without a result has no `duration_ms` and no `turns`, and neither has an attempt noted by
Lydite 0.5.3 or earlier. The `status --json` of 0.5.3 does not have these three keys.

### The tokens of a model

| Key | Value | Meaning |
|---|---|---|
| `model` | text | the model, as Claude Code names it, or the model of the attempt when Claude Code gives no detail by model; `?` if its name cannot be written in the thread |
| `input` | integer | input tokens, without those of the cache |
| `output` | integer | output tokens, thinking included |
| `cache_read` | integer | input tokens read from the cache |
| `cache_write` | integer | input tokens written to the cache |

A counter that Claude Code did not give is 0; a model whose counters are all 0 is not listed. When a hand ended without a
result, or its result came without its counts, these are the tokens it had said it used until then, which can be fewer than
it did.

### A proof run

| Key | Value | Meaning |
|---|---|---|
| `kind` | text | `base`: the wave's proof, on the commit the wave starts from, before any hand; `task`: the proof of a task, in the sandbox of its hand; `red_first`: the same proof, on the commit that sandbox started from, with only the test files added; when the task has several `red` lines, one run with all their files, then, if it fails as it must, one with those of each line alone; `merge`: a proof on the merge of the work of a task, before the branch of the wave moves: the wave's, then one run for each own proof of a task replayed there |
| `task` | text or `null` | the `name` of the task; `null` for a `base` |
| `attempt` | integer or `null` | the `n` of the attempt; `null` for a `base` and a `merge` |
| `started` | instant | when Lydite set out to play it |
| `ended` | instant | `started` plus the time that the proof took, which a change of the machine's clock does not alter; never before `started`. On Linux, the time that the machine spent asleep is not counted |

A run says when, not how it ended. A `base` was green, and every `merge` of a task was if it is `assembled`. The `task` run of a
green attempt was green; an attempt can be red although its proof was green, when another check turned its work down.

Hands work side by side, so runs can overlap, and a run can come in the list after one that started later. A `base` run
starts before the wave is `opened`; in a `split`, it is the proof of the plan to come.

A proof that is still playing has no run yet, and the run of a `task` or a `red_first` comes only when its attempt ends.
Until then, nothing here tells a hand at work from its proof being played: `lydite status --live` does, see
[live.md](live.md) *(not in 0.5.3)*.

No run does not always mean no proof. An earlier Lydite noted no times: today, a wave with a `branch`, or a `split`, that has
no `base` run comes from one, unless its launch died, or could not write a line (6006), while it opened the wave; nothing
tells for `copies`. A proof has no run either when its launch was killed, or its wave had already stopped (7012), before
Lydite noted it, when the `reason` of its attempt says `the hand panicked`, or when the note failed, which Lydite says on
stderr; [thread.md](thread.md#vaguepreuve) has the whole list. Such a time is unknown, not zero.

To time a hand without its proof, go from the `started` of its attempt to the `started` of its `task` run. That includes the
plan's formatting command and, in the attempt that follows an `outage`, the minute that Lydite waits first.

### A ceiling

| Key | Value | Meaning |
|---|---|---|
| `micro_dollars` | integer | what the hands of the launch may spend together, the reserve included |
| `review_reserve_micro_dollars` | integer | the part of it that only a review may use |

The object does not say how much of it the launch has used, and its `cost` does not either: against the ceiling, a hand at
work counts for the `plafond` of its profile, and so does a hand that ended without a full account of its spend, or for
more if it said more; a hand whose program could not start counts for nothing. A task that had no room is `refused`, with
the code 7027; while a retry waits for room, its task still reads `running`. The `status --json` of 0.5.3 does not have
the key `ceiling`.

### A cost

| Key | Value | Meaning |
|---|---|---|
| `estimated_micro_dollars` | integer | the attempts priced with the profile's `prix` or, on an Anthropic API key, at the list price that Claude Code announces |
| `subscription_micro_dollars` | integer | the equivalent that Claude Code announces when it names no API key: a subscription, but also a bearer token or a cloud provider |
| `unknown_attempts` | integer | the attempts with no usage in the thread, or a part of it without a price, the running ones included, and so is one that a stop or a refused key held back while it waited after an outage, although it spent nothing |

If `unknown_attempts` is not 0, the two sums are partial. They can be short by a little even when it is 0: a killed hand
of Claude Code that is priced with `prix` is counted only for what it had said it used. A hand of the kind `commande`
that started and gave no count, or one that contradicts itself, is priced at its whole `plafond`, or more.

### A refusal

| Key | Value | Meaning |
|---|---|---|
| `code` | integer | the code, listed in [refusals.md](refusals.md) |
| `rule` | text | the rule |
| `seen` | text | what Lydite saw |
| `fix` | text | what to do about it |

## The state of a task

The first line that applies. `lydite status` judges a task the same way, in other words, for the last wave and the waves
linked to it.

| `state` | When | `faith` |
|---|---|---|
| `assembled` | its work is merged into the branch, and the wave's proof is green there; from the first release after 0.5.2, so are the own proofs of the tasks merged there | `observed` |
| `refused` | Lydite refused it | `observed` |
| `impossible` | its hand said that no honest code passes the proof | `declared` |
| `set_aside` | its last attempt failed | `observed` or `declared` |
| `taken` | its hand's work was taken; in a wave with a plan, no merge is noted yet, and none will come if the launch stopped | `observed` or `declared` |
| `interrupted` | an attempt had started when the launch was interrupted | `inferred` |
| `silent` | its attempt has not ended, and its lease is over | `inferred` |
| `running` | an attempt has started | `inferred` |
| `waiting` | nothing has started | `inferred` |

## The state of a launch

| `state` | When |
|---|---|
| `ended` | it wrote its end |
| `running` | it did not write its end, it is the last one, and a launch holds the state folder |
| `interrupted` | it did not write its end, and the folder is free or another launch came after |
| `unknown` | its last wave has no `vague.lancement` line: an older Lydite wrote it, or the launch died while it opened its wave. A `running` hand there proves nothing |

The thread does not name launches: Lydite groups the waves that one process opened in a row. Three cases can be read wrong:

- two launches that ran at once, before 0.3.0;
- a launch that was killed, followed by another with the same process number and no plan file, as can happen in a container;
- a launch that was killed reads `running` while a new one holds the folder and has not written its first line.

## What may change

As long as `schema` is 1, no key of this page goes away, or changes its name, its type or its meaning, and no word changes
its meaning. A new key may come without notice, and so may a new word (a `state`, a `kind`) or a new code of refusal: let a
key you do not know pass, and show an unknown word as it is.

Nothing else is promised: not the order of the keys, not the size of the object, not the wording nor the language of the
texts, not the time it takes. Lydite reads the whole thread and checks every seal at each call, in one pass, so the time
grows with the thread: we saw about 0.1 second on a synthetic thread of 10 MB, and about 0.9 second on one of 100 MB.
Lydite 0.5.3 or earlier hashes the thread from its start for each seal: we saw 4 to 6 seconds on threads of 7 to 10 MB.
To follow a wave, do not call it every second: call it when `fil.jsonl` has grown, and also now and then when it has
not, because `running`, `interrupted` and `silent` change without a new line.

The lines behind the object are described in [thread.md](thread.md).
