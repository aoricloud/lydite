# Write a conductor

A conductor is one Python script that runs an agent for Lydite, in place of Claude Code: it reads the task on its
input, runs the agent, and writes one line that says how it ended and what it used. A profile of the kind
`sorte = commande` names it.

**Where this stands.** In this version, Lydite starts no hand of this kind yet (refusal 6042). Such a hand needs Linux:
its wall is held there only. Hermes Agent is the only agent tried, through [`hermes.py`](hermes.py), with a stand-in for
the provider: no real model has worked through it.

- [`example.py`](example.py) is a conductor to copy. As it is, it calls no model. Put your agent in its `work`.
- [`exchange.json`](exchange.json) is one whole exchange: a request, and a result.

Try your copy without Lydite, from the root of this repository. It works in the folder where you run it:

```bash
python3 -c 'import json; print(json.dumps(json.load(open("conducteurs/exchange.json"))["request"]))' > request.json
python3 -I conducteurs/example.py < request.json
```

No wall holds the agent there. Once it is a real one, run it in an empty folder, outside this repository. The key of
this request is a fake: pass a real one through a pipe, never in `request.json`, which git does not ignore.

## How Lydite starts it

- **The command** is `<programme> -I <copy>`, with no other argument. `programme` is a Python that your profile names.
  `-I` keeps Python from loading files of the task's folder.
- **One file.** You accept the bytes of your script with the profile, and Lydite runs a copy of those bytes. Nothing
  stands next to the copy: a second file of yours is not there to import. Change the script, and you accept the profile
  again.
- **The folder** where it starts is a copy of the repository for this task; a second try finds it as the first one left
  it. The agent works there, and what git sees there at the end is its work: keep the agent's own files (state, logs)
  in `TMPDIR`, or the try fails (7013), or Lydite commits them. `HEAD` stays where it is: Lydite commits the work
  itself, and does not take a folder where someone else committed.
- **The wall** holds the script, the agent and all that they start. They write in that folder and in `TMPDIR`, which is
  erased at the end. They read the system and what the profile's `lecture` opens: name the agent's own installation
  there. They reach the host of `api`, and those of `reseau`.
- **The environment** is a short list: `PATH`, `HOME`, `USER`, `LANG`, `LC_ALL`, `TZ`, `CARGO_HOME`, `RUSTUP_HOME`,
  `TMPDIR`, and the proxy of the wall: `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` and the same four in small
  letters (`http_proxy`, `https_proxy`, `all_proxy`, `no_proxy`). An agent that does not go through that proxy reaches
  nothing. `HOME` is a path that the wall closes, but for what `lecture` opens.
- **To start again** with another Python, as `hermes.py` does, run your own path (`__file__`) again before you read the
  input and before the agent starts.

## What it receives

One line of JSON on its input, in UTF-8, then the input closes. Nobody answers the agent after that: run it in the mode
where it asks for no approval.

| Field | What it is |
|---|---|
| `consigne` | the task, whole: give it to the agent as it is |
| `modele` | the model to call, and the only one; a second try can name another |
| `api` | the address of the provider's API |
| `cle` | the provider's key |
| `prix.entree`, `prix.sortie`, `prix.cache_lu`, `prix.cache_ecrit` | the prices of the model, in dollars per million tokens: input, output, cached input read, cached input written |
| `plafond` | what this hand may spend, in dollars |

The key is in this line and nowhere else: not in the environment, not in an argument, not in a file.

## What it gives back

One line of JSON on its output, in UTF-8, that ends with a line break. Lydite believes the **first** line whose `type`
is `result`, and drops every other. So keep the output for yourself, and send elsewhere what the agent and its commands
print, as `example.py` does. A line longer than 4 MiB is lost. So is a line with half a character (a lone surrogate) or
`NaN`, which Python writes without an error.

| Field | What Lydite does with it |
|---|---|
| `type` | `result`, always |
| `subtype` | `success`; else the hand failed: `error_max_budget_usd` when it stopped at `plafond`, and the task is not tried again; `error_during_execution` for the rest, and the task is tried again once |
| `is_error` | `false` with `success`, else `true` |
| `result` | after a success, the agent's last answer, whole: Lydite reads its last line, and its `RED:` lines. After a failure, the error: a second try is given its end |
| `api_error_status` | the HTTP status when the provider failed. 408, 429 or 500 and more: the task starts again once, and this try is not held against it. 401: the key is refused, and no other hand starts. Any other, or `null`: an ordinary failure |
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
| `usage` with zeros, when no model was called | nothing |
| no `result` line, or no count that can be read | the whole `plafond`, or the tokens already read if they cost more |
| a count that contradicts itself | the whole `plafond`, or its tokens if they cost more |
| the hand never started | nothing |

A count contradicts itself in three cases:

- it announces more dollars, in `total_cost_usd` or in the sum of the `costUSD`, than its tokens are worth at the prices
  of the request;
- it says `error_max_budget_usd`, and its tokens are worth less than `plafond`;
- the tokens of `modelUsage` do not add up to those of `usage`.

So, in your script:

- Add up **every** call to the provider, those of a failed hand too, and give `usage` with an error as with a success.
- When you do not know, leave `usage` out. Never write zeros in its place: a hand that spent money could then count for
  nothing.
- Read the tokens once, and compute the dollars from what you read: an agent that still counts between two readings
  makes the line contradict itself.
- Stop the agent at `plafond` yourself: Lydite cannot stop a call to a model. This is a brake, not a guarantee. The
  limit that holds is the one you set at your provider.
- Lydite kills the hand at its `delai_main`. It has given no count then, costs the whole `plafond`, and is not tried
  again. The request has no field for this delay: give your agent a shorter one.

## What it never does

- **Write the key**: not in a file, an argument, the answer or the error output. Lydite looks for it in what the hand
  leaves, and refuses the task if it is there (7023). It is a net for an accident: the agent holds the key, so use one
  made for this, with a limit. If your agent is a program that reads its key from a variable, set it for that program
  only (`env=`), not in `os.environ`.
- **Leave its output to the agent**, or write a second `result` line.
- **Exit before it has given its count**, even when the agent fails.
- **Commit**, or move `HEAD`.
