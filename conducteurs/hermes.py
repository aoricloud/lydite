"""The conductor for Hermes Agent: it runs one hand for Lydite, through the Python library of Hermes.

It was tried with Hermes Agent 1.1.3 (TRIED, below) and a stand-in for the provider: no real model has worked through
it, and no other agent was tried.

It is made to run behind Lydite's wall, in the folder of the task. Start it with `python3 -I`: otherwise, a `PYTHONPATH`
that leads to that folder would load its files instead of Python's own. It reads one line of JSON on its input:

    {"consigne": "<the task>", "modele": "<model>", "api": "https://<host>/<path>", "cle": "<the key itself>",
     "prix": {"entree": 0.30, "sortie": 1.20, "cache_lu": 0.006, "cache_ecrit": 0.30}, "plafond": 0.50, "delai": 3600}

`prix` is in dollars per million tokens (input, output, cached input read, cached input written; the last two are worth
`entree` when absent), `plafond` in dollars, and `delai` in seconds. The script writes one line of JSON on its output,
the `result` line that Lydite already reads from Claude Code: finished or failed, the answer, the tokens, the cap
reached, a failure of the provider, a refused key. Of an answer or an error longer than 300,000 characters, it gives the
end. Everything that Hermes prints goes to the error output, as it is. The exit code is 0 for a finished hand, else 1.

The API: Hermes picks its form by the address, as its version 1.1.3 is written. It speaks OpenAI's chat completions,
except at the addresses where it knows another one: Anthropic's messages when the address ends in `/anthropic`, OpenAI's
responses at api.openai.com. Only chat completions were tried.

The key: Hermes sends it to the address of `api`, and this process keeps it in memory. The script puts it neither in a
variable of the environment, nor in an argument, nor in a file, and takes it out of the line it writes if it has twelve
characters or more; the error of a provider can still show its last characters there. It is not masked in what Hermes prints on the error output, whose end
Lydite can repeat when a hand fails. The hand is not kept from it: its commands run under the same account. Give it a key
of its own, with a limit at your provider if there is one.

The cap: it is a brake that the hand itself holds, not a guarantee. The script checks it before each call that Hermes
makes to the model, also when Hermes calls again inside a turn, so the last call can pass it: a hand that finished then
has finished, and one that failed is said to have reached its cap. Inside one call, Hermes can send the same request
again, without a check: for instance, up to twice when the connection breaks the answer, and once after a server error.
The script knows what Hermes counts, and no more. Hermes 1.1.3 counts an answer cut at its length limit (1.0.8 did not),
but not most answers that the connection breaks, nor an HTTP error, though the provider may bill them: when the
connection broke each answer, we saw up to 27 requests leave in a row, for a count of zero, before the hand failed. With
prices of zero, the cap never stops anything. The hand also stops after 200 turns, and when Hermes has counted, since
the last check, an answer and no token: one that stops before its end can be such an answer, and the count of the hand
is then lost.

The time: Lydite kills the hand at `delai`, and its count is lost. The script stops Hermes a minute before, or a tenth of
`delai` before if that is less, and gives what Hermes counted. If Hermes does not stop in half of that time, the script
writes its line without it: a call that runs at that moment is not in the count. Code that holds Python itself can keep
the script past its time.

The files: Hermes keeps its state in a new temporary folder, which the script removes at the end; a hand that is killed
leaves it. On an error, Hermes writes there a copy of its request, with the first eight and the last four characters of
the key. The mask that Hermes puts on what looks like a key is off, so that the hand reads your files as they are: what it
reads goes to the provider as it is, and the logs of Hermes, in that folder, are not masked either.

The settings below are settings, not barriers: only the wall is one. Nobody is there to approve, so Hermes refuses the
commands that it finds dangerous, and its file tools refuse to write AGENTS.md, CLAUDE.md, SOUL.md and .cursorrules.

With `--check`, it forms the agent, gives it no task, and says which version of Hermes it found; `consigne`, `cle` and
`delai` are then not needed.

It looks for Hermes where its installer puts it, `~/.hermes/hermes-agent`, and for its Python in `~/.hermes/installs`.
What it finds there is a link: with Hermes 1.1.3, it leads to `~/.hermes/tools`, which the wall must open too.
"""

import contextlib
import hashlib
import json
import math
import os
import sys
import tempfile
import threading
import time
from pathlib import Path

# The version of Hermes Agent with which whole tasks went through this script, with a stand-in for the provider.
TRIED = "1.1.3"

# A hand that turns in circles stops here, whatever it costs.
MAX_TURNS = 200

# The characters of the answer, or of the error, that the line keeps, from its end: Lydite reads the last line, and loses
# a whole line longer than 4 MiB, where JSON writes some characters as twelve.
MAX_TEXT = 300_000

# The script stops Hermes this many seconds before the end of its time, or a tenth of that time before if it is less.
MARGIN = 60

# The failures of the provider that Lydite tells from an ordinary one: the class that Hermes gives, and the HTTP status
# that stands for it. It starts the task again for an outage, without counting it against the hand, and starts no other
# hand with a key that is refused. A timeout or a host that does not answer is an ordinary failure.
KEY_REFUSED = "key_refused"  # not a class of Hermes, which has one for a 401 and a 403
STATUSES = {KEY_REFUSED: 401, "rate_limit": 429, "upstream_rate_limit": 429, "server_error": 500, "overloaded": 503}

# The two ways of Hermes to the model, for an answer that streams and for one that does not. Inside a turn, it asks
# again through them, after an answer cut short for instance, without its `step_callback`.
CALLS = "_interruptible_streaming_api_call", "_interruptible_api_call"

# The end of a hand when Hermes, another version maybe, did not call the script before its turns or its calls.
UNHELD = "error_during_execution", "Hermes did not call the script as expected: its cap may not have held", None

# The settings of Hermes for this hand; JSON is also YAML.
# raccourci: without compression, a hand that fills the context of its model fails; put it back once the calls that
# Hermes makes beside the hand (a summary) are counted in its spending.
SETTINGS = {
    "agent": {
        "offline_wait_minutes": 0,  # six hours by default
        "auto_recovery_cycles": 1,  # five by default: five minutes when the wall refuses the host
        "coding_context": "off",
        "environment_probe": False,
    },
    # Nobody is there to approve a command that Hermes finds dangerous: it is refused.
    "approvals": {"single_query_mode": "deny"},
    "compression": {"enabled": False},
    # Hermes would add its own lines after the answer; Lydite reads the last one.
    "display": {"file_mutation_verifier": False, "turn_completion_explainer": False},
    "model_catalog": {"enabled": False},
    "security": {"allow_lazy_installs": False},
}


def hermes_code():
    return Path.home() / ".hermes" / "hermes-agent"


def hermes_python():
    """The Python of this installation of Hermes, found as Hermes does: by the folder of its code."""
    code = hermes_code().resolve(strict=True)
    install = hashlib.sha256(str(code).encode()).hexdigest()[:16]
    facts = json.loads((hermes_code().parent / "installs" / install / "facts.json").read_text(encoding="utf-8"))
    python = Path(facts["packages"]["venv"]["environment"]) / "bin" / "python"
    python.stat()  # an error here names the file; the one of os.execv does not
    return python


def reason(error):
    return f"{type(error).__name__}: {error}"


def amount(value):
    """Dollars or seconds that a limit can count with: neither negative, nor infinite, nor not a number."""
    number = float(value)
    if not 0 <= number < math.inf:
        raise ValueError(f"{number} is not an amount")
    return number


class Hand:
    """One hand: what it was asked, what it spent, and the one line it writes."""

    def __init__(self, output):
        self.output = output
        self.start = time.monotonic()
        self.key = None
        self.model = "unknown"
        self.prices = {"input": 0.0, "output": 0.0, "cache_read": 0.0, "cache_write": 0.0}
        self.agent = None
        self.counted = 0, 0  # the answers and the tokens already seen
        self.watched = False  # Hermes has called `before_turn`
        self.calls = 0  # the calls to the model that came through `checked`
        self.seen = 0, 0  # these calls, and the answers that Hermes counted, when a turn starts
        self.stop = None
        self.late = None  # the stop that the time gave, when nothing had stopped the hand before
        self.code = None  # the exit code, once the line is written
        self.writing = threading.Lock()

    def read(self, line, check):
        request = json.loads(line)
        self.key = str((request.get("cle") if check else request["cle"]) or "").strip()
        self.task = request.get("consigne") if check else request["consigne"]
        if not isinstance(request["modele"], str):
            raise TypeError("`modele` is not a text")
        self.model, self.api = request["modele"], request["api"]
        self.cap = amount(request["plafond"])
        self.delay = amount(request.get("delai", 120) if check else request["delai"])
        prices = request["prix"]
        entree = amount(prices["entree"])
        self.prices = {
            "input": entree,
            "output": amount(prices["sortie"]),
            "cache_read": amount(prices.get("cache_lu", entree)),
            "cache_write": amount(prices.get("cache_ecrit", entree)),
        }

    def tokens(self):
        """What Hermes counted since the start; `input` leaves out the cached tokens, so none is counted twice."""
        # raccourci: Hermes leaves out most answers that the connection breaks; count each call here once a hand is seen
        # to pass its cap that way.
        tokens = {kind: int(getattr(self.agent, f"session_{kind}_tokens")) for kind in (*self.prices, "reasoning")}
        answers, total = self.agent.session_api_calls, sum(tokens.values())
        if answers > self.counted[0] and total <= self.counted[1]:  # Hermes counts the answer, and no token
            raise ValueError("the provider answers without saying how many tokens it used")
        self.counted = answers, total
        return tokens

    def cost(self, tokens):
        return sum(tokens[kind] * price for kind, price in self.prices.items()) / 1e6

    def spent(self):
        return self.cost(self.tokens())

    def form(self, state):
        """Form the agent. No task is given yet: Hermes may read the provider's list of models."""
        # Those of the shell that started Lydite would win over what follows: with TERMINAL_CWD, which Hermes gives to
        # every command it runs, the hand would work in another folder than its own.
        for name in [name for name in os.environ if name.startswith(("HERMES_", "TERMINAL_"))]:
            del os.environ[name]
        for name, folder in (("HOME", "home"), ("INSTALL_STATE_DIR", "install"), ("GATEWAY_LOCK_DIR", "locks")):
            (state / folder).mkdir()
            os.environ[f"HERMES_{name}"] = str(state / folder)
        os.environ["TMPDIR"] = tempfile.tempdir = str(state)  # what Hermes leaves behind goes with the folder
        (state / "home" / "config.yaml").write_text(json.dumps(SETTINGS), encoding="utf-8")
        os.environ["HERMES_SINGLE_QUERY_SESSION"] = "1"  # nobody is there to approve a command
        os.environ["HERMES_REDACT_SECRETS"] = "false"  # else the hand reads a mask in place of the text of a file
        sys.path.insert(0, str(hermes_code()))
        from run_agent import AIAgent

        self.agent = AIAgent(
            base_url=self.api,  # no provider is named: Hermes goes by the address
            api_key=self.key or "none",  # without one, Hermes would look for another key of the person
            model=self.model,
            max_iterations=MAX_TURNS + 1,  # at its own bound, Hermes calls the model once more, for a summary
            enabled_toolsets=["file", "terminal"],
            quiet_mode=True,
            skip_context_files=True,
            skip_memory=True,
            skip_background_review=True,
            step_callback=self.before_turn,
        )
        self.agent._skip_prompt_cache_warming = True  # calls that Hermes would make between two turns
        for name in CALLS:  # an agent without one of them does not start: its cap would not hold
            if not callable(call := getattr(self.agent, name)):
                raise TypeError(f"`{name}` cannot be called")
            setattr(self.agent, name, self.checked(call))
        self.spent()  # an agent whose spending cannot be read does not start

    def before_turn(self, turn, *_):
        """Stop the hand if it must stop, and return why. Hermes swallows what this raises, and would go on."""
        self.watched = self.watched or turn != 0  # 0 is a call, by `checked`
        if stop := self.judge(turn) or (UNHELD if turn and self.unheld() else None):
            self.stop = self.stop or stop  # the time can have set it meanwhile
        if self.stop:
            self.late = None  # it wanted another call: it had not finished
            self.agent.interrupt("stopped by the conductor")
        return self.stop

    def checked(self, call):
        """One of the CALLS of Hermes, which does not leave if the hand must stop."""

        def ask(*args, **kwargs):
            self.calls += 1
            if self.before_turn(0):
                raise InterruptedError("stopped by the conductor")  # what Hermes raises there for a stop
            return call(*args, **kwargs)

        return ask

    def unheld(self):
        """Hermes counted an answer in this turn, and no call came: another version may reach the model another way."""
        (calls, answers), self.seen = self.seen, (self.calls, getattr(self.agent, "session_api_calls", 0))
        return self.seen[0] == calls and self.seen[1] > answers

    def judge(self, turn):
        """Why the hand must stop, or None."""
        try:
            if not self.spent() < self.cap:  # reached, or not a number
                return "error_max_budget_usd", f"the hand stopped at its cap of ${self.cap:g}", None
            if turn > MAX_TURNS:
                return "error_max_turns", f"the hand stopped after {MAX_TURNS} turns", None
        except Exception as error:  # noqa: BLE001 (no readable spending, no cap: the hand stops)
            return "error_during_execution", f"the spending cannot be read: {reason(error)}", None
        return None

    def watch_the_time(self):
        """Stop Hermes before Lydite kills this script, and go without it if it does not stop."""
        margin = min(MARGIN, self.delay / 10)
        end = self.start + self.delay - margin
        for when, what in ((end, self.time_is_up), (end + margin / 2, self.go_without_hermes)):
            timer = threading.Timer(max(when - time.monotonic(), 0), what)
            timer.daemon = True
            timer.start()

    def time_is_up(self):
        if not self.stop:
            # The last answer may have reached the cap, and no other turn came since.
            reached = self.judge(0) if self.agent else None
            why = f"the hand stopped before its time was up ({self.delay:g} s): Lydite would have lost its count"
            self.late = late = reached or ("error_during_execution", why, None)
            self.stop = self.stop or late
        if self.agent:
            self.agent.interrupt("stopped by the conductor")

    def go_without_hermes(self):
        while not self.stop:  # `time_is_up`, late too, has not said why yet
            time.sleep(0.01)
        os._exit(self.write(*self.stop))

    def run(self):
        """Run the task to its end, and return the `subtype`, the text and the failure class of the result."""
        if self.stop:  # the time was up before the agent was formed
            return self.stop
        end = self.agent.run_conversation(user_message=self.task)
        answer, why = str(end.get("final_response") or ""), str(end.get("turn_exit_reason") or "no end reason")
        finished = end.get("completed") and not end.get("failed") and not end.get("interrupted")
        # Hermes also says `completed` of a model that answers nothing, and of an error of its own.
        finished = finished and why.startswith("text_response")
        # Hermes can finish its work as the time stops it; a hand stopped before a turn has not finished.
        if self.stop and not (finished and self.stop is self.late):
            return self.stop
        if finished:
            held = self.watched and self.calls and not self.unheld()
            return ("success", answer, None) if held else UNHELD
        error, failure = str(end.get("error") or f"{why} {answer}".strip()), end.get("failure_reason")
        if failure == "auth" and error.startswith("HTTP 401"):
            failure = KEY_REFUSED
        return "error_during_execution", error, failure

    def ended(self, subtype, text):
        line = {"type": "result", "subtype": subtype, "is_error": subtype != "success", "result": text}
        return line | {"duration_ms": round((time.monotonic() - self.start) * 1000)}

    def write(self, subtype, text, failure=None, **more):
        """Write the `result` line, once; if it cannot be formed, a short one that says so. Return the exit code."""
        with self.writing:  # the time can be up while Hermes ends
            if self.code is not None:
                return self.code
            try:
                line = json.dumps(self.line(subtype, text, failure) | more)
            except Exception as error:  # noqa: BLE001 (Lydite waits for a line, whatever Hermes returned)
                subtype = "error_during_execution"
                line = json.dumps(self.ended(subtype, f"the result cannot be formed: {type(error).__name__}"))
            self.output.write(line + "\n")
            self.output.flush()
            self.code = 0 if subtype == "success" else 1
            return self.code

    def line(self, subtype, text, failure):
        """The `result` line. Without a readable count, it has no `usage`: Lydite must not read zero."""
        text = text.encode(errors="replace").decode()  # Lydite cannot read a line that holds half a character
        if len(self.key or "") >= 12:  # a shorter one is a word, such as `none`, that the answer can hold too
            text = text.replace(self.key, "[key]")
        text = text[-MAX_TEXT:]
        line = self.ended(subtype, text) | {"api_error_status": STATUSES.get(failure)}
        try:
            if text == UNHELD[1] and not getattr(self.agent, "session_api_calls", 0):
                raise ValueError("Hermes counted no answer")  # it gave one: this zero is not its spending
            tokens = self.tokens() if self.agent else dict.fromkeys((*self.prices, "reasoning"), 0)
            # Of these tokens, not of a second reading: Hermes may have counted an answer in between, and Lydite takes a
            # line that announces more dollars than its tokens are worth for a lost count.
            cost = self.cost(tokens)
        except Exception as error:  # noqa: BLE001 (another version of Hermes may count otherwise)
            print(f"the tokens cannot be read: {reason(error)}", file=sys.stderr)
        else:
            # The last call can reach the cap with no turn after it: Lydite must not start this task again.
            if self.agent and line["is_error"] and subtype != "error_max_budget_usd" and not cost < self.cap:
                text = f"the hand reached its cap of ${self.cap:g}, then failed: {text}"
                line |= {"subtype": "error_max_budget_usd", "result": text}
            line["num_turns"] = int(getattr(self.agent, "session_api_calls", 0))
            line["total_cost_usd"] = cost
            line["usage"] = {
                "input_tokens": tokens["input"],
                "output_tokens": tokens["output"],
                "cache_read_input_tokens": tokens["cache_read"],
                "cache_creation_input_tokens": tokens["cache_write"],
                "output_tokens_details": {"thinking_tokens": tokens["reasoning"]},
            }
            line["modelUsage"] = {
                self.model: {
                    "inputTokens": tokens["input"],
                    "outputTokens": tokens["output"],
                    "cacheReadInputTokens": tokens["cache_read"],
                    "cacheCreationInputTokens": tokens["cache_write"],
                    "thinkingTokens": tokens["reasoning"],
                    "costUSD": cost,
                }
            }
        return line


def version():
    """The version of the Hermes found, as Hermes says it, or None; `pyproject.toml` can say another one."""
    try:
        from hermes_cli.version_info import get_version_info

        return str(get_version_info().display_version)
    except Exception:  # noqa: BLE001 (a version that cannot be read is said, and stops nothing)
        return None


def drive(hand, check):
    line = sys.stdin.buffer.readline()  # as bytes: the line is in UTF-8, whatever the language of the machine
    # Neither Hermes nor the commands it starts hold the input, or the output where the result goes.
    os.dup2(os.open(os.devnull, os.O_RDONLY), 0)
    os.dup2(2, 1)
    try:
        folder = tempfile.TemporaryDirectory(prefix="hermes-", ignore_cleanup_errors=True)
    except OSError as error:  # the disk is full, or nothing can be written
        return hand.write("error_during_execution", f"Hermes does not start: {reason(error)}")
    with folder as state:
        more = {}
        step = "the request cannot be read"
        try:
            hand.read(line, check)
            hand.watch_the_time()
            step = "Hermes does not start"
            hand.form(Path(state))
            if check:
                found = version()
                more = {"tried": TRIED} | ({"found": found} if found else {})
                end = "success", f"Hermes Agent {found or '(no version)'} starts; tried with {TRIED}", None
            else:
                step = "Hermes stopped"
                end = hand.run()
        except BaseException as error:  # noqa: BLE001 (Lydite waits for a result, whatever happened)
            end = hand.stop or ("error_during_execution", f"{step}: {reason(error)}", None)
        try:
            return hand.write(*end, **more)
        finally:
            with contextlib.suppress(BaseException):  # the result is written: it counts
                hand.agent.close()


def main(arguments):
    check = "--check" in arguments
    hand = Hand(os.fdopen(os.dup(1), "w", encoding="utf-8"))
    if unknown := set(arguments) - {"--check", "--in-hermes"}:  # a mistyped `--check` must not start a hand
        return hand.write("error_during_execution", f"unknown argument: {' '.join(sorted(unknown))}")
    if "--in-hermes" in arguments:
        return drive(hand, check)
    # Start again with the Python of Hermes, before the input is read: the profile names a Python that lasts, when that
    # of Hermes moves with each update.
    try:
        python = hermes_python()
        os.execv(python, [str(python), "-I", "-B", os.path.abspath(__file__), "--in-hermes", *arguments])
    except (OSError, RuntimeError, ValueError, KeyError, TypeError) as error:
        return hand.write("error_during_execution", f"Hermes is not found: {reason(error)}")


if __name__ == "__main__":
    code = main(sys.argv[1:])
    with contextlib.suppress(Exception):
        sys.stdout.flush()
    # Not sys.exit: a thread of Hermes that still writes would abort the exit, and lose a finished hand.
    os._exit(code)
