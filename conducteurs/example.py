"""A conductor to copy: put your agent in `check` and `work`. As it is, it calls no model and writes one small file.

README.md, next to this file, is the contract: what Lydite sends, what it reads, how it counts, and what a conductor
never does.
"""

import json
import os
import sys
import time


def work(request):
    """Replace this body: run your agent on request["consigne"], stop it at request["plafond"] dollars and just before
    request["delai"] seconds, and return the fields of its `result` line, as README.md lists them. Leave `usage` out if
    you do not know it: zeros say that nothing was spent, as here. Close your files first: the script stops at once."""
    with open("example.txt", "w", encoding="utf-8") as file:
        file.write("hello\n")
    return {"subtype": "success", "result": "I wrote example.txt.", "usage": {"input_tokens": 0, "output_tokens": 0}}


def check(request):
    """Replace this body too: form your agent, without a task, a key or a call. An error says that it does not start.
    Add the version of the agent that you find, `found`, and the one with which a whole task went through, `tried`."""
    return {"subtype": "success", "result": "the agent starts"}


def formed(line, key, start):
    """The line as Lydite can read it, without the key: no `NaN`, no half character, and less than 4 MiB."""
    line |= {"result": str(line.get("result"))[-500_000:], "duration_ms": round((time.monotonic() - start) * 1000)}
    text = json.dumps(line, default=str, ensure_ascii=False, allow_nan=False)
    if len(key) >= 12:  # Lydite looks for no shorter one: it is a word, such as `none`, that the line can hold too
        text = text.replace(json.dumps(key, ensure_ascii=False)[1:-1], "[key]")
    return text.encode(errors="replace").decode()


def main():
    start = time.monotonic()
    request = json.loads(sys.stdin.buffer.readline())
    key = request.get("cle", "")  # now: `work` may take it out of the request; `check` has none
    # Lydite believes the first `result` line. Keep the output for it: what the agent prints goes to the error output.
    output = os.fdopen(os.dup(1), "w", encoding="utf-8")
    os.dup2(2, 1)
    sys.stdout = sys.stderr
    try:
        line = {**(check if "--check" in sys.argv else work)(request), "type": "result"}
        line["is_error"] = bool(line.get("is_error")) or line["subtype"] != "success"
        text = formed(line, key, start)
    except BaseException as error:  # noqa: BLE001 (Lydite needs a line, even when the agent calls sys.exit)
        # Without `usage`: what the agent spent before this error is not known, and zero would be a lie.
        line = {"type": "result", "subtype": "error_during_execution", "is_error": True}
        text = formed(line | {"result": f"{type(error).__name__}: {error}"}, key, start)
    output.write(text + "\n")
    output.flush()
    return 1 if line["is_error"] else 0


if __name__ == "__main__":
    os._exit(main())  # not sys.exit: a thread of the agent that still writes could turn a finished hand red
