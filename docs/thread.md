# The thread

The thread is the journal of Lydite: `fil.jsonl`, in the state folder (`LYDITE_DOSSIER`, or by default
`$XDG_STATE_HOME/lydite`, else `~/.local/state/lydite`; `%USERPROFILE%\.lydite` on Windows). Lydite notes each step of
a wave there, and `lydite status` is read from it. This page is for a program that reads it.

The thread is private: it holds objectives, outputs of hands and of proofs, a reviewer's remarks, and paths of the
machine. Do not publish it.

If you only need to know where the waves stand, do not read the thread: `lydite status --json` already does it, and
checks the seals. See [status-json.md](status-json.md).

## Reading it

One line, one JSON object, in UTF-8, ended by `\n`. Lines are only added; Lydite never changes nor removes one. The
order of the lines is the order of the facts: do not sort them by their instants. A [`vague.preuve`](#vaguepreuve) line comes
after the proof it times, sometimes well after: its place does not say when the proof ran, its `debut` and its `fin` do.

- Read bytes, and cut them on `\n` only (in Python, not `splitlines()`).
- What follows the last `\n` is still being written: leave it for the next read.
- Skip an empty line, and a line that is not a JSON object: a write cut short (a killed process, a full disk) leaves one.
- Read `v` first. Skip a line whose `v` is missing or is not an integer. If it is another integer than 2, stop: this page
  does not describe that thread.
- Ignore a type you do not know.
- On Windows, open the file sharing write, or Lydite cannot add its line. Python's `open` and Rust's default do.

A wave can go for more than an hour without a line: nothing is written while a hand works, while a proof runs or while
Lydite waits for the CI.

## Values

A value is a text, an integer of 0 or more, a boolean or `null`; nothing is nested. In the tables below:

- **list**: a text with one element per line; the empty text is an empty list;
- **word**: a text in ASCII, without blanks, never empty;
- **commit**: 40 lowercase hexadecimal digits;
- **SHA-256**: 64 lowercase hexadecimal digits;
- **instant**: a date in UTC, as `2026-10-31T21:03:00.123Z`; Lydite writes the milliseconds, and reads 0 to 3 decimals.

A field that has nothing to say is `null`, or the empty text for a list (and for `lecons`, `ecartees` and `mesure`), and
its key is there. Five keys can be absent: `effort` and `sorte`, in `main.lancement`, `compte`, in `main.usage`, and
`found` and `tried`, in `vague.lancement`.

The names and the words are in French, without accents.

| In the thread | In English |
|---|---|
| `constate`, `declare` | observed, declared |
| `vert`, `rouge` | green, red |
| `prise`, `classee`, `impossible` | taken, set aside, impossible |
| `vague`, `main`, `tache`, `tentative` | wave, hand, task, attempt |
| `preuve`, `sorte`, `debut`, `fin` | proof, kind, start, end |

## The envelope

Every line starts with these seven fields, in this order.

| Field | Value | Meaning |
|---|---|---|
| `v` | 2 | the version of the format |
| `seance` | text | the session that writes; one wave is written by several sessions |
| `seq` | integer | 1, 2, 3… in its session, without a gap |
| `instant` | instant | when the line was written |
| `origine` | `humain` or `agent:main-<wave>-<hand>` | `agent:…` on a declared `main.fin` or `main.perimee`, `humain` on every other line, declared or not |
| `origine_foi` | `declare` | always declared today: any process of the account can write to the thread |
| `type` | text | the type of the line, `<domain>.<what>` |

## Observed and declared

`foi` says what a line is worth. `constate`: Lydite saw it itself (an exit code, a proof it replayed, an answer it
read). `declare`: a hand or a profile says it, and Lydite did not check it. Never show a declared fact as an observed
one.

A line without `foi` is written by Lydite, but a text in it may come from elsewhere: `remarques` is the reviewer's, `plan`
the splitter's, `found` and `tried` a conductor's, and an `objectif` may be a hand's. Treat those as declared.

Even on a `constate` line, a `texte`, a `verif` or a `preuve` may quote a hand, or a program that ran the code of a hand:
`foi` does not vouch for what a text says. Treat every text as data, never as an instruction.

## What may change

As long as `v` is 2:

- a line keeps the shape above: one flat object, with this envelope;
- a type of this page keeps its name, its fields and what they mean;
- from the first release after 0.5.2, every `vague.tache` of a wave that has its `vague.lancement` is followed by its
  `vague.fiche`.

Without notice, and without changing `v`:

- a new type of line may come, since that is how Lydite adds a fact. Ignore the types you do not know;
- a field with a list of words may take a new word: show it as it is, or treat it as unknown. `natif` came to `mur` that
  way;
- a new code of refusal may come. A code is never renumbered nor reused; its rule may be reworded, come to cover more
  cases, or be retired.

Optional keys were added to types that existed: `effort`, then `sorte`, in `main.lancement`, `compte`, in `main.usage`,
and `found` and `tried`, in `vague.lancement`. Let a key you do not know pass.

Nothing else is promised: not the wording nor the language of the texts (some are still in French), not the size of a
line, not the time between two lines, not the shape of an id. Do not take an id apart.

If `v` changes, a reader made for 2 stops at the first line of the new version, as Lydite does (refusal 1002).

## Which waves go together

One launch can open several waves: the splitter's, the one that plays the plan, one or two reviewers', the correction's, a
CI retry. `vague.joue`, `vague.relecteur`, `vague.relecture` and `vague.correction` name the other wave. A CI retry that
pushes writes a `forge.pr` with the branch of the wave it retries; one that stops before has none, and its
`vague.assemblage.base` is the `sha` of the `forge.pr` it retried: if several earlier waves have that `sha` in their
`forge.pr` (the one with `foi` `constate`), the last of them. The base alone does not make a retry, since a plan can be
launched from that commit: the `role` of its `main.consigne` is `relance`, or its first `forge.refus` is 8011. The launch
itself has no id in the thread.

## Three states that no line says

- **A hand is running**: its wave belongs to the latest launch, a launch holds the state folder, its last `main.debut` has
  no `main.fin`, and it has no `vague.refus`. A hand past its lease never gets a `main.fin`: it gets a `vague.refus` 7004.
  A launch that was killed leaves a `main.debut` with nothing after it.
- **The CI is awaited**: a `forge.pr` with neither `forge.ci` nor `forge.refus`, while the launch runs. A CI that never
  answers ends in a `forge.refus` 8008.
- **A launch was interrupted**: its last wave has a `vague.lancement` and no `vague.fin`, and nothing holds the folder, or a
  later launch has opened a wave.

The thread does not say whether a launch holds the folder. `lydite status --json` does: read `running`.

The merge of the pull request is not in the thread: ask GitHub.

## The seal

A `vague.sceau` line gives the length of the thread and the SHA-256 of these bytes. To check one, hash the first `octets`
bytes of the file: the hash must be `empreinte`, and `octets` must not go past the start of the line of the seal. A seal
that does not hold says that a line before it was changed or removed. It says nothing of a line added after it, nor of a
thread rewritten with its seals redone; the receipt of a pull request, off the machine, keeps the seal noted just before
its body was built, or built again after the correction of a red CI.

`lydite status` checks every seal and exits 2 on the first that does not hold. `lydite launch` says it before its first
hand, and does not stop for it: the waves it opens go to the same file. Lydite does not repair, move or delete the
thread. To start again, move `fil.jsonl` to another folder while no launch runs, and keep it: the next launch starts a new
thread, without the earlier waves, and the spend that the daily quota counts starts again from zero. In 0.5.3 or earlier,
`lydite launch` says nothing of a broken seal.

## The lines of a wave

### `vague.ouverte`

A wave opens.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `n` | integer, 1 to 10,000 | how many hands it has, numbered from 1 |
| `depot` | text | the path of the target repository on this machine |
| `verifier` | text or `null` | for copies (`--n`), the command Lydite replays after each hand; `null` without one, for a wave that has a plan, and for a splitter or a reviewer |
| `objectif` | text | the objective |

### `vague.assemblage`

The wave has a plan: its tasks are merged into one branch. Copies, a splitter and a reviewer have no such line.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `branche` | text | the branch, `lydite/vague-<wave>` |
| `base` | text | the full SHA of the commit the branch starts from; the proof passed there before any hand started |
| `preuve` | text | the proof command of the wave |

### `vague.joue`

The wave plays the plan that a splitter wrote.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `decoupage` | text | the splitter's wave, another one |

### `vague.correction`

The wave corrects what a review called blocking in another wave.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave of the correction |
| `corrige` | text | the wave it corrects, another one |

### `vague.relecteur`

The wave is a reviewer's, and it reviews another wave. The line says that a review starts, not that it was taken.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the reviewer's wave |
| `relue` | text | the wave it reviews, another one |

### `vague.tache`

One task of the plan, one line per task, before any hand starts.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand that takes the task |
| `id` | text | the id of the task in the plan |
| `depend` | list | the ids of the tasks it waits for, the ones Lydite added included (two tasks that share a file run one after the other) |
| `preuve` | text | the proof command of the task: its own, or the wave's |
| `objectif` | text | the objective of the task; it can be long |

### `vague.fiche`

What the plan and the profile ask of a task, and allow it. One line per `vague.tache`, right after it, so before any hand
starts. A model or an effort that the plan does not give is the profile's.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand that takes the task |
| `modele` | word or `null` | the model of the first attempt; `null` for a bare hand |
| `relance` | word or `null` | the model of the retry |
| `effort` | `low`, `medium`, `high`, `xhigh`, `max` or `null` | the effort of the first attempt; `null`: Claude Code takes its default, and another agent its own |
| `effort_relance` | the same | the effort of the retry |
| `fichiers` | list or `null` | the only paths the task may change; one that ends in `/` is a folder and all it holds; `null`: the plan sets no bound |
| `critique` | boolean | whether it is critical, so that a reviewer reads its work: the plan marks it, or Lydite split the plan from an issue; `false` for a correction, even one that a second reviewer reads |
| `rouge` | list, `declared` or `null` | the tests that must fail before the fix, each with the files it reads after it, separated by blanks; `declared`: the hand names them; `null`: not asked |
| `empreintes` | list | the files the plan pins, `<file> <SHA-256>` each, split at the last blank |
| `proteges` | list | the paths that the profile protects, even from a task whose `fichiers` allow them; `.agents/skills/` is always there. `.claude/`, refused to every hand (7006), and the other names that Lydite always protects (`AGENTS.md` and others, 7018) are not in this list |
| `foi` | `declare` | always declared: nothing has run yet, and a model asked for is not a model that answered |

Three things the plan can also ask are not here: the texts it requires (`exact`), the files Lydite places itself (`place`;
their hashes are among the pins) and its formatting command (`forme`).

### `vague.rapport`

The plan was born of a hermes-security report.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `scan` | `scan_` and 24 lowercase hexadecimal digits | the scan |
| `constat` | `hsf_` or `cand_` and 24 lowercase hexadecimal digits | the finding |

### `vague.issue`

The wave plays the plan split from an issue. Lydite copies neither the title nor the body of the issue into the thread;
what the splitter writes may quote them.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `issue` | integer, 1 or more | the number of the issue |

### `vague.seuil`

The launch that opens this wave has a ceiling (`lydite launch … --ceiling <dollars> --review-reserve <dollars>`). It is
written once for a launch, on its first wave, when that wave opens; a launch without a ceiling writes none, and neither
does Lydite 0.5.3 or earlier.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `plafond` | integer | the ceiling, in millionths of a dollar |
| `reserve` | integer, 1 or more, below `plafond` | the part of it that only a review may use, in millionths of a dollar |

What the launch has counted is not in the thread: do not work it out from the `main.usage` lines, because a hand without a
full account of its spend counts there for nothing, or for a part (a hand of the kind `commande`
that started: for its whole `plafond` or more, which `compte` says), and against the ceiling for its whole `plafond` or
more. A task that had
no room has a `vague.refus` 7027.

### `vague.lancement`

A launch has just opened this wave. It is the last line of the opening: no hand has started yet.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `version` | word | the version of the Lydite that launches |
| `plan` | SHA-256 or `null` | the SHA-256 of the file given to `--plan`; `null` for any other wave (copies, a splitter, the wave of a split plan, a reviewer, a correction, a CI retry) |
| `found` | text | the version of its agent that the conductor of a `commande` hand says it finds, when Lydite tries it before the first hand; **the key is absent** when it says none |
| `tried` | text | the version that it says it was tried with; **the key is absent** when it says none |

`found` and `tried` are absent for Claude Code, and for the later waves of a launch: a reviewer, a correction, a CI retry.
The conductor writes both itself, and Lydite keeps 200 characters of each. `lydite status --json` does not show them.

### `vague.decoupage`

A splitter's plan was taken.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the splitter's wave |
| `taches` | integer, 1 to 10,000 | how many tasks the plan has |
| `empreinte` | SHA-256 | of the text of the plan |
| `plan` | text | the plan, as the splitter wrote it |

### `vague.fusion`

A task was merged into the branch of the wave, and the proof of the wave is green there; from the first release after
0.5.2, so are the own proofs of the tasks merged there.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand whose work was merged |
| `sha` | text | the new head of the branch |
| `verif` | text | the end of the output of the wave's proof |
| `foi` | `constate` | always observed: only Lydite merges |

### `vague.refus`

Lydite refuses a task. The last of `vague.fusion` and `vague.refus` wins: a refusal that follows a fusion undoes it.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `code` | integer, 1000 to 9999 | the code of the refusal, listed in [refusals.md](refusals.md) |
| `regle` | text | the rule |
| `preuve` | text | what Lydite saw |
| `correction` | text | what to do about it |
| `verif` | text or `null` | the end of the output of the last proof played at the merge, the wave's or a task's own; `null` if it did not run, or if it said the provider's key (7023), in its output or in the name of a host that it asked for |

### `vague.preuve`

Lydite played a proof of the wave, from `debut` to `fin`. One line per proof, green or red, written once it is over: a proof
that is still playing has none yet. A proof never gets one when it could not start, or start again after it was killed from
outside; when its launch was killed first; when its wave did not open or had already stopped (7012); when its attempt ended
on `the hand panicked`; or when the line itself could not be written. If that is the line of the `base`, the wave does not
open (6006); if it is another, Lydite says so on stderr and the wave goes on.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `sorte` | `base`, `tache`, `rouge_dabord` or `fusion` | which proof: see below |
| `main` | integer, 1 to 10,000, or `null` | the hand whose work it judges; `null` for `base` |
| `tentative` | integer, 1 to 10,000, or `null` | the attempt; `null` for `base` and `fusion` |
| `debut` | instant | the machine's clock just before Lydite played it |
| `fin` | instant | `debut` plus the time that the proof took, which a change of that clock does not alter; never before `debut`. On Linux, the time that the machine spent asleep is not counted |

- `base`: the wave's proof on the commit the wave starts from, before any hand. It ran before `vague.ouverte`, but its line
  comes just before `vague.lancement`. A splitter's wave has one too: the proof of the plan to come, which Lydite plays
  again when it opens the wave of that plan. A base whose proof is red (6022), or says the provider's key (6046), opens no wave, so it leaves no line. Today
  every wave that has a `vague.assemblage` and its `vague.lancement` has this line, unless an earlier Lydite, which timed no
  proof, wrote it.
- `tache`: the proof of the task, or the `verifier` of copies, in the sandbox of the hand. The line comes after the end of
  the attempt: its `main.fin` and its `main.rouge`, or its `main.perimee`.
- `rouge_dabord`: red first, the same proof on the commit that the sandbox of the hand started from, with only the test
  files added. Its line follows the one of `tache`. When the task has several `red` lines, one line follows for each
  replay: all their files first, then, if that one is red, those of each line alone.
- `fusion`: a proof on the merge of the work of the hand, before the branch of the wave moves. The first is the wave's proof;
  if it is green, one follows for each own proof replayed there, of the tasks already merged, then of this one, until the
  first red. The lines come after the `vague.fusion` or the `vague.refus`.

The line does not say how the proof ended; other lines do. A `base` was green. The `fusion` lines of a hand were all green
if its `vague.fusion` is there; if its `vague.refus` has the code 7008, the last one was red and those before it green. But
if the `verif` of that refusal is `null`, the red proof could not start, and has no line: they were all green.
A `main.rouge` says that every `rouge_dabord` of the attempt failed, as it must. For a
`tache`, a green `main.fin` means a green proof; a red one does not mean a red proof, since another check may have turned
the work down: its `texte` says why.

The time covers what Lydite does to play the proof, such as setting up the wall, and both plays of a proof that was killed
from outside. It does not cover the plan's formatting command (`forme`), which runs before.

### `vague.relecture`

A review was taken.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the reviewer's wave |
| `relue` | text | the wave it reviewed, another one |
| `n` | integer, 0 to 10,000 | how many remarks |
| `bloquantes` | integer, 0 to `n` | how many of them are blocking |
| `remarques` | text | the remarks, as the reviewer wrote them |

### `vague.verdict`

Which head was reviewed, and by whom. It follows its `vague.relecture`.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the reviewer's wave |
| `relue` | text | the wave it reviewed, another one |
| `sha` | commit | the head it reviewed |
| `profil` | word or `null` | the reviewer's profile; `null` for a hand that declares none |
| `empreinte` | word or `null` | the SHA-256 of that profile |
| `modele` | word or `null` | the reviewer's model |

### `vague.sceau`

A seal: at this length, the thread had this SHA-256. See [The seal](#the-seal).

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave that seals |
| `octets` | integer, 1 or more | the length of the thread, in bytes, that the seal covers |
| `empreinte` | SHA-256 | of these bytes |

### `vague.fin`

The launch exits. One line per launch, on the last wave it opened.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the last wave the launch opened |
| `code` | integer, 0 to 255 | the exit code of the launch |

## The lines of a hand

### `main.bail`

The lease of an attempt: past this instant, Lydite takes nothing from it (refusal 7004). The launch still waits for the
hand to return before it exits.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `echeance` | instant | the end of the lease: a limit, not an estimate |

### `main.debut`

The attempt starts.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt: 1, then 2 for a retry (one more after an API outage) |

### `main.lancement`

What the plan and the profile declare for this attempt. A bare hand, which declares nothing, has no such line.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `profil` | word | the name of the profile |
| `empreinte` | word | the SHA-256 of the profile |
| `sorte` | `commande` | the hand is not Claude Code; **the key is absent** for Claude Code |
| `modele` | word | the model of this attempt |
| `effort` | `low`, `medium`, `high`, `xhigh` or `max` | the declared effort; **the key is absent** when none is declared |
| `mur` | `exige`, `demande` or `natif` | what the profile asks of the wall: required (the proof is replayed by srt), only requested, or required with the proof replayed in Lydite's native wall |
| `reglages` | text | the exact JSON passed to the hand as `--settings`. For the kind `commande`, a JSON that Lydite writes for this line: its script (`conductor`: `file`, the path in the profile, and `sha256`; what runs is a copy of these bytes, in the state folder), and the rules of its wall that come from the profile, named as srt names them (`filesystem`, `network`). They leave out what the wall adds, among which: it closes everything at the root of the disk that is neither the system's nor named in `lecture`, refuses to write a few names that tools run or obey (`.vscode`, `.mcp.json`, `.gitmodules`…), if they are already in the sandbox, and the folder that holds one (`.claude`), opens to read the copy of the script and what holds the wall itself (`bwrap`, `lydite-reseau` and the folder of its socket), and to write the temporary folder of the hand |
| `reglages_depot` | list | the settings files of the repository found in the sandbox at the start, `<path> <hash>` each |
| `foi` | `declare` | always declared: what the plan and the profile say, not what the hand does |

### `main.fournisseur`

The provider that the profile names. No line when it names none.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `fournisseur` | word | the host of the profile's `api` |
| `foi` | `declare` | always declared: Lydite does not check who answers there |

### `main.consigne`

What the hand received, before it starts.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `role` | `main`, `decoupeur`, `relecteur`, `correction` or `relance` | a hand of a task, the splitter, the reviewer, the hand of a correction, the hand that retries a red CI |
| `consigne` | SHA-256 | of the exact text sent; the text is kept in `consignes/<SHA-256>.txt` in the state folder. A hand of the kind `commande` reads the text of `systeme` first, then this one, in the same message |
| `systeme` | SHA-256 or `null` | of its system prompt file, kept the same way |
| `lecons` | text | the lessons given, `<name> <SHA-256>`, one per line; a name that holds the provider's key has `[key]` in its place |
| `ecartees` | text | the names of the lessons not given, one per line, in the same way |
| `mesure` | text | the settings of the profile's `mesure` key, one per line; empty unless the profile sets that key, meant for measurement benches |

### `main.constat`

What Claude Code answered when the hand opened. The line is written when the attempt ends, not when it starts. A bare
hand, a hand of the kind `commande`, a late result and a killed launch have none.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `version` | text or `null` | the version of Claude Code |
| `mur_actif` | boolean or `null` | whether Claude Code answered that its wall is on; `null` if nothing said so |
| `foi` | `constate` | always observed: Lydite read this answer, which says nothing of how well the wall holds |

### `main.usage`

What an attempt used, one line per model. An attempt with no usage has none, unless its hand is of the
kind `commande` and started: without a count, it has one line, at its ceiling (`compte`).

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `modele` | word | the model; `?` if its name cannot be written as a word |
| `entree` | integer | input tokens |
| `sortie` | integer | output tokens |
| `cache_ecrit` | integer | cache tokens written |
| `cache_lu` | integer | cache tokens read |
| `reflexion` | integer | thinking tokens, already counted in the output |
| `micro_dollars` | integer | the spend, in millionths of a dollar: an estimate, never an invoice |
| `base` | `forfait`, `estime` or `inconnu` | where the spend comes from: the equivalent that Claude Code announces when it names no API key (a subscription, but also a bearer token or a cloud provider); an estimate, at the profile's `prix` or, on an Anthropic API key, at the list price that Claude Code announces; or unknown (the spend is then 0). The day's quota counts `estime` alone |
| `compte` | `plafond` | a hand of the kind `commande` started, and its count is missing or contradicts itself (the tokens of its detail do not add up to those of its total, it announces more dollars than its tokens are worth, or its ceiling reached when they are worth less): `micro_dollars` is what Lydite puts in its place, the whole `plafond` of the profile, or the price of the tokens already read if that is more; **the key is absent** when its count holds, and always for Claude Code |
| `foi` | `declare` | always declared: what the hand counted, or what Lydite puts in its place (`compte`) |

A counter that Claude Code did not give is 0. When a hand ended without a result, or its result came without its counts, the
counters are what it had said until then, and `reflexion` is always 0; a hand of the kind `commande` says nothing before
its result, so without one they are all 0.

### `main.duree`

How long the hand of an attempt took, and in how many turns, as its result says. It comes after the `main.usage` lines of
the attempt, and before its `main.fin` or its `main.perimee`. An attempt has none when that result says neither, or when
the hand ends without one; nor has one that Lydite 0.5.3 or earlier noted. Such a number is
unknown, not zero.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `duree_ms` | integer or `null` | the time it took, in milliseconds (`duration_ms` in Claude Code's result), without what Lydite runs after the hand, such as the proof |
| `tours` | integer or `null` | its turns (`num_turns` in Claude Code's result) |
| `foi` | `declare` | always declared: Lydite did not measure them |

### `main.fin`

The attempt ends.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `couleur` | `vert` or `rouge` | green or red |
| `foi` | `constate` or `declare` | green and observed: Lydite replayed the proof and it passed; for a splitter or a reviewer, Lydite read the file it left and accepted it. Green and declared: there was no proof to replay, and only the hand says so. Red and observed: Lydite saw it. Red and declared: the hand said that its task is impossible |
| `texte` | text | what the hand answered (green), the error (red), or the hand's reason (impossible) |
| `verif` | text or `null` | the end of the output of the proof; `null` if it did not run, or if the provider's key was found in what the hand left (7023) |

A declared `main.fin` or `main.perimee` carries the origin of its hand.

### `main.perimee`

A result that came after its lease. Nothing of it is taken. The fields are those of `main.fin`.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `couleur` | `vert` or `rouge` | green or red |
| `foi` | `constate` or `declare` | as for `main.fin` |
| `texte` | text | as for `main.fin` |
| `verif` | text or `null` | as for `main.fin` |

### `main.rouge`

Lydite saw the test of the task fail on the base with only the test files added.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `base` | commit | the commit where the test failed |
| `fichiers` | list | the tests and what they read, `<file> <SHA-256>` each; split at the last blank |
| `verif` | text | the end of the failing output; when the task has several tests, it is the output of the replay with all of them, after a line of Lydite that says that each one alone fails too |

### `main.coupure`

The attempt ended on an outage of the API. After the first outage of a task the hand starts again, and that attempt is not
a retry; a second outage sets the task aside. A hand of the kind `commande` whose tokens are worth its `plafond` does not
start again, and its task is refused (7019). After a `lydite stop`, once the API has refused the key or the login of
another hand, or once a proof has said the provider's key and stopped the wave, the hand does not start again, and the
task is refused (7024, 7025 for a refused key, 7023 for a key that a proof said). If this comes
during the pause before the next attempt, that attempt is in the thread, from its `main.bail` to a red `main.fin`,
although its hand never started. When the launch has a ceiling and no room for it, the hand waits, with no line, or the
task is refused (7027).

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `tentative` | integer, 1 to 10,000 | the attempt |
| `statut` | 408, 429, or 500 and more | the HTTP status |

### `main.verdict`

Lydite's decision on the hand.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `verdict` | `prise`, `classee` or `impossible` | taken, set aside, or declared impossible by the hand; if its first attempt said so but the proof passed on its work, it said so again at its retry |
| `foi` | `constate` or `declare` | taken and declared: only the hand says that its work is right. Impossible is always declared |

For a task of a plan, `prise` is not the end: a `vague.fusion` or a `vague.refus` follows.

### `main.gel`

The commit Lydite froze from the sandbox of a hand it took, in a wave with a plan.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `sha` | commit | the frozen commit |

### `main.empreintes`

The files that the plan pins have the SHA-256 it writes, in the frozen commit. A mismatch at the end of an attempt turns it
red (`main.fin`); one that only shows in the frozen commit is a refusal (7022). Neither writes this line.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `main` | integer, 1 to 10,000 | the hand |
| `sha` | commit | the frozen commit |
| `fichiers` | list | the pinned files, `<file> <SHA-256>` each |

## The lines of the forge

### `forge.poussee`

Lydite is about to push. The line comes first: if it cannot be written, nothing is pushed.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `branche` | text | the remote branch |
| `sha` | commit | the commit |

### `forge.pr`

The pull request that carries the wave. A CI retry writes its own line, with the branch and the number of the pull request it retries.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `branche` | text | the branch |
| `base` | text | the branch it targets |
| `sha` | commit | the head |
| `numero` | integer, 1 or more | the number |
| `url` | text | the address |
| `foi` | `constate` or `declare` | observed: Lydite read the answer of `gh` |

### `forge.ci`

The verdict of the CI. Nothing is written while Lydite waits for it.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `numero` | integer, 1 or more | the number of the pull request |
| `sha` | commit | the commit judged |
| `couleur` | `vert` or `rouge` | green or red |
| `texte` | text | one line per check, `<name> : <outcome>`, and from the first release after 0.5.2 `<name> (<event>) : <outcome>` for a run; from the first release after 0.5.3, a name is on one line and cut at 100 characters; if red, the end of the log follows, except under a profile of the kind `commande`, where Lydite does not read it |
| `foi` | `constate` or `declare` | observed: Lydite read it from GitHub |

### `forge.refus`

Lydite goes no further with this wave: the forge stopped, or its review did, even without a pull request.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `code` | integer, 1000 to 9999 | the code of the refusal, listed in [refusals.md](refusals.md) |
| `regle` | text | the rule |
| `preuve` | text | what Lydite saw |
| `correction` | text | what to do about it |

### `forge.rangement`

What Lydite removed once the work was pushed.

| Field | Value | Meaning |
|---|---|---|
| `vague` | text | the wave |
| `retires` | list | the folders and the branches removed |
