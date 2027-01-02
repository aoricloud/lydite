# Write a conductor

A conductor is one Python script that runs an agent for Lydite, in place of Claude Code: it reads the task on its
input, runs the agent, and writes one line that says how it ended and what it used. A profile of the kind
`sorte = commande` names it.

**Where this stands.** Such a hand needs Linux: its wall is held there only. Hermes Agent is the only agent tried,
through [`hermes.py`](hermes.py), with a stand-in for the provider: no real model has worked through
it. The [README](../README.md#without-claude-code-hermes) of Lydite shows a profile.

- [`example.py`](example.py) is a conductor to copy. As it is, it calls no model. Put your agent in its
  `check` and its `work`.
- [`exchange.json`](exchange.json) is one whole exchange: a request, and a result.

Try your copy without Lydite, from the root of this repository, with its path in `copy`. It works in a new empty folder:

```bash
copy=$PWD/conducteurs/example.py
(
  lydite=$PWD
  cd "$(mktemp -d)" && pwd >&2
  python3 -c 'import json, sys; print(json.dumps(json.load(open(sys.argv[1]))["request"]))' \
    "$lydite/conducteurs/exchange.json" | python3 -I "$copy"
)
```

The key of this request is a fake one. Do not put a real one there: no wall holds the agent in this trial, so it can
read and change all that your account can. It can also find another key of yours, in a variable or in your home folder,
and spend with it: turn off every other provider of your agent first.

## How Lydite starts it

- **The command** is `<programme> -I <copy>`, with no other argument, or with `--check` for [the check](#the-check).
  `programme` is a Python that your profile names. `-I` keeps Python from loading files of the task's folder.
- **One file.** You accept the bytes of your script with the profile, and Lydite runs a copy of those bytes. Nothing
  stands next to the copy: a second file of yours is not there to import. Change the script, and you accept the profile
  again.
- **The folder** where it starts is a copy of the repository for this task; a second try finds it as the first one left
  it. The agent works there, and what git sees there at the end is its work: keep the agent's own files (state, logs)
  in `TMPDIR`, or the try fails (7013), or Lydite commits them. `HEAD` stays where it is: Lydite commits the work
  itself, and does not take a folder where someone else committed.
- **The wall** holds the script, the agent and all that they start.
  - They write in that folder and in `TMPDIR`, which is erased at the end. A write elsewhere is refused, or is lost with
    the wall.
  - They read the system (`/usr`, `/etc` and the like), what the profile's `lecture` opens, Lydite's own programs, and
    the whole `.git` folder of your repository, with its history and its settings: keep no token in `.git/config`. All
    the rest is closed: your home folder, `/opt`, `/srv`, `/mnt` and the like.
  - `.git` is read-only: `git add`, `git stash` and `git commit` fail. The wall refuses to open a Unix socket: `tmux`, or
    a process pool of Python 3.14, does not start. A program can still make a pair of sockets for its own
    processes (`socketpair`), as a stream or as packets, not as datagrams.
  - In `lecture`, name the folders of the agent's code, never the one where it keeps its keys. Lydite refuses a file
    called `.env` or `auth.json`, in capitals or not, named there, or at the root of a folder named there (6009), and a
    folder that it cannot list. It looks no deeper.
  - They reach the host of `api`, and those of `reseau`.
- **The environment** is a short list: `PATH`, `HOME`, `USER`, `LANG`, `LC_ALL`, `TZ`, `CARGO_HOME` and `RUSTUP_HOME`,
  each only if Lydite has it; `TMPDIR`; and the proxy of the wall: `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`
  and the same four in small letters (`http_proxy`, `https_proxy`, `all_proxy`, `no_proxy`). An agent that does not go
  through that proxy reaches nothing.
- **To start again** with another Python, run it with `-I`, your own path (`__file__`), the arguments you got, and one
  that says that it is done, as `hermes.py` does with `--in-hermes`. Without that argument, the script starts itself
  again until its time is up, and costs the whole `plafond`. Do it before you read the input, and before the agent
  starts.

## The check

`lydite doctor <profile>` runs your script once with `--check` after its path, in the wall of a hand and in an empty
folder that is erased afterwards. So does `lydite launch`, once, before its first hand. Form your agent there, and stop.

- The request has neither `consigne` nor `cle`, and no host can be reached: call no model. Its `modele` is the one of the
  profile: another, that `relance`, `relecteur` or a task names, is not tried before its hand starts.
- Give back one `result` line, as below: `success` if the agent starts, else an error that says why. No count is read.
- Two more fields say the version of the agent, as short texts: `found`, the one that the script finds, and `tried`, the
  one with which a whole task went through your script, even with a stand-in for the provider. If no task did, leave
  `tried` out. `lydite doctor` shows `found`, and compares it with `tried` if you give both; `lydite launch` notes both,
  and says so when they differ or when `found` is missing.
- The script has 120 seconds. An error, or no `result` line, is the refusal 6045. So is the provider's key in what the
  script prints there: it found it somewhere else, and the key is to be revoked.

Your script must know `--check`. Lydite judges only the `result` line and the exit code: it cannot see that a script took
the check for a task, and its `success` then passes for a good answer.

## What it receives

One line of JSON on its input, in UTF-8, then the input closes. Nobody answers the agent after that: run it in the mode
where it asks for no approval.

| Field | What it is |
|---|---|
| `consigne` | the task, whole: give it to the agent as it is |
| `modele` | the model to call, and the only one; a second try can name another |
| `api` | the address of the provider's API, as the profile writes it. Lydite does not know which form of API answers there: say in your script which one it speaks |
| `cle` | the provider's key |
| `prix.entree`, `prix.sortie`, `prix.cache_lu`, `prix.cache_ecrit` | the prices of the model, in dollars per million tokens: input, output, cached input read, cached input written |
| `plafond` | what this hand may spend, in dollars |
| `delai` | the seconds that this run has, from its start: Lydite then kills it |

The key is in this line and nowhere else: not in the environment, not in an argument, not in a file.

## What it gives back

One line of JSON on its output, in UTF-8, that ends with a line break. Lydite believes the **first** line whose `type`
is `result`, and drops every other. So keep the output for yourself, and send elsewhere what the agent and its commands
print, as `example.py` does. A line longer than 4 MiB is lost. So is a line with half a character (a lone surrogate) or
`NaN`, which Python writes without an error.

| Field | What Lydite does with it |
|---|---|
| `type` | `result`, always |
| `subtype` | `success`; else the hand failed: `error_max_budget_usd` when it stopped at `plafond`, and the task is not tried again; `error_during_execution` for the rest, and the task is tried again once, unless its tokens are worth `plafond` |
| `is_error` | `false` with `success`, else `true` |
| `result` | after a success, the agent's last answer, whole, or its end if it is too long for the line: Lydite reads its last line, and its `RED:` lines. When a launch has no proof to play (no `--verify`, no plan), that last line must be `PREUVE: vert`, which the task asks for, or the hand is red. After a failure, the error: a second try is given its end |
| `api_error_status` | the HTTP status when the provider failed. 408, 429 or 500 and more: the task starts again once, and this try is not held against it, unless its tokens are worth `plafond`. 401: the key is refused, and no other hand starts. Any other, or `null`: an ordinary failure |
| `duration_ms`, `num_turns` | noted, and nothing more |
| `total_cost_usd` | never a substitute for the tokens, which Lydite prices itself. If you give it, compute it from the tokens of this line, at the prices of the request |
| `usage.input_tokens` | the input tokens neither read from a cache nor written to one |
| `usage.output_tokens` | the output tokens, reasoning included |
| `usage.cache_read_input_tokens`, `usage.cache_creation_input_tokens` | the input tokens read from a cache, and written to one; leave them out if there is none |
| `usage.output_tokens_details.thinking_tokens` | the reasoning, already in the output: noted, not counted again |
| `modelUsage.<model>.inputTokens`, `modelUsage.<model>.outputTokens`, `modelUsage.<model>.cacheReadInputTokens`, `modelUsage.<model>.cacheCreationInputTokens`, `modelUsage.<model>.thinkingTokens`, `modelUsage.<model>.costUSD` | the same tokens and dollars by model. Leave `modelUsage` out, or make its tokens add up to those of `usage` |

Then the script exits within 10 seconds, else Lydite stops it and keeps the result. The code is 0 for a success: after a
success, another code turns the hand red. When a hand fails, Lydite can show the end of the error output.

## How Lydite counts it

| What Lydite reads | What the hand costs |
|---|---|
| `usage` with its input and output tokens | these tokens, at the prices of the profile |
| `usage` with zeros, when no model was called | nothing; without `modelUsage`, `lydite status` and the receipt count its cost as unknown |
| no `result` line, or no count that can be read | the whole `plafond`, or the line's tokens if they cost more |
| a count that contradicts itself | the whole `plafond`, or its tokens if they cost more |
| the hand never started | nothing for the day's quota and for `--ceiling`; `lydite status` and the receipt count its cost as unknown |

A cost counted as unknown shows as `+ unknown` after the known cost of other hands, and as `unknown` alone if there is
none.

A hand that fails with tokens worth its `plafond` or more is never tried again, whatever its line says (7019).

A count contradicts itself in three cases:

- it announces more dollars, in `total_cost_usd` or in the sum of the `costUSD`, than its tokens are worth at the prices
  of the request;
- it says `error_max_budget_usd`, and its tokens are worth less than `plafond`;
- the tokens of `modelUsage` do not add up to those of `usage`.

Against the ceiling of a launch (`--ceiling`), a hand whose count is lost costs the dollars that its line announces, if
they are more.

So, in your script:

- Add up **every** call to the provider, those of a failed hand too, and give `usage` with an error as with a success.
- When you do not know, leave `usage` out. Never write zeros in its place: a hand that spent money could then count for
  nothing.
- When the provider fails (a 4xx, a 5xx, a cut connection), keep the count that you have, and add only the tokens that
  this answer says, if it says any. Without `usage`, each failure of a provider that served nothing would cost the whole
  `plafond`. The provider can still bill more than it says: Lydite does not see it.
- Read the tokens once, after the agent has stopped, and compute the dollars from what you read: an agent that still
  counts between two readings makes the line contradict itself.
- Stop the agent at `plafond` yourself: Lydite cannot stop a call to a model. Check it before each call, not only before
  each turn: an agent can call the model several times in one turn, after an answer cut short for instance. This is a
  brake, not a guarantee. The limit that holds is the one you set at your provider.
- Stop the agent before `delai`, which for a hand is the profile's `delai_main`, and write your line. The task tells the
  agent that it is stopped a minute before `delai`, or a tenth of `delai` before if that is less: do not stop it sooner.
  A hand that Lydite kills has given no count, costs the whole `plafond`, and is not tried again. One that stops by
  itself costs what it says; its error is an ordinary one, so the task is tried again once, unless its tokens are worth
  `plafond`.

## What to turn off in the agent

The wall holds what the agent reaches, not what it does with its time and your money. Before you run it behind Lydite:

- every other provider, and the search for another key;
- the calls beside the task that you do not count: a summary, a review in the background, a title;
- its memory from one task to the next, its updates, and what it installs on the way;
- its questions: nobody is there to approve;
- what it prints on the output, where only your `result` line goes;
- its state outside `TMPDIR`: in the folder of the task, it counts as the work.

## What Lydite checks, and what it does not see

Lydite checks:

- that the script is the one that you accepted, before each hand;
- that the agent starts behind the wall ([the check](#the-check)), as far as your script says so;
- the `result` line: its form, its exit code, and a count that agrees with itself;
- the work: the files that changed, and the proof, if the launch has one, which it plays itself;
- that the key is not in what the hand leaves (the next section says where, and in which forms).

It does not see:

- whether `found`, `tried`, the answer or the tokens are true: your script writes them;
- a call that your script does not count, or that goes on after `plafond`;
- which command of the agent wrote the line. They all run under the account of your script: one of them could read the
  key in its memory, or write a `result` line before it does. No test covers this.

## What it never does

- **Write the key**, or its two ends: not in a file, an argument, the answer or the error output. Lydite looks for its
  last sixteen characters in all that the hand prints, in the output of its proofs and of the formatting command, in the
  names of the hosts that it or they ask for, and in the files that it changed, with their names; and, in what it keeps
  of these, for its first eight, `...` and its last four. Both are looked for in UTF-8 and in UTF-16, the last characters
  of a key of twelve characters or more, and the two ends of a longer one. Found, the task is refused (7023), with no second try. When a proof said it, after a merge or in a task that
  depends on another, or when it is found anywhere else in such a task once its proof has run, no other hand of the
  wave starts, and nothing of it is pushed. It is a net for an accident: the agent holds the key, so use one made for
  this, with a limit. It does not see a key cut or encoded in another way, nor one written only in lower case, except
  in the name of a host, nor one in a file that git ignores or in `TMPDIR`.
- **Put the key in its own environment**. If your agent is a program that reads its key from a variable, set it for that
  program only, and keep the rest: `env={**os.environ, "NAME": key}`.
- **Leave its output to the agent**, or write a second `result` line.
- **Exit before it has given its count**, even when the agent fails.
- **Commit**, or move `HEAD`.
