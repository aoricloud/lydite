"""A conductor to copy: put your agent in `work`. As it is, it calls no model and writes one small file.

README.md, next to this file, is the contract: what Lydite sends, what it reads, how it counts, and what a conductor
never does.
"""

import json
import os
import sys
import time


def work(request):
    """Replace this body: run your agent on request["consigne"], stop it at request["plafond"] dollars, and return the
    fields of its `result` line, as README.md lists them. Leave `usage` out when you do not know it: zeros say that
    nothing was spent, as here. Close your files first: the script stops at once when this returns."""
    with open("example.txt", "w", encoding="utf-8") as file:
        file.write("hello\n")
    return {"subtype": "success", "result": "I wrote example.txt.", "usage": {"input_tokens": 0, "output_tokens": 0}}


def main():
    start = time.monotonic()
    request = json.loads(sys.stdin.buffer.readline())
    # Lydite believes the first `result` line. Keep the output for it: what the agent prints goes to the error output.
    output = os.fdopen(os.dup(1), "w", encoding="utf-8")
    os.dup2(2, 1)
    sys.stdout = sys.stderr
    try:
        line = {**work(request), "type": "result"}
        line["is_error"] = line["subtype"] != "success"
    except BaseException as error:  # noqa: BLE001 (Lydite needs a line, even when the agent calls sys.exit)
        # Without `usage`: what the agent spent before this error is not known, and zero would be a lie.
        text = f"{type(error).__name__}: {error}"
        line = {"type": "result", "subtype": "error_during_execution", "is_error": True, "result": text}
    # The error of a provider can repeat the key, and Lydite cannot read half a character.
    line["result"] = str(line.get("result")).replace(request["cle"], "[key]").encode(errors="replace").decode()
    line["duration_ms"] = round((time.monotonic() - start) * 1000)
    output.write(json.dumps(line, default=str) + "\n")
    output.flush()
    return 1 if line["is_error"] else 0


if __name__ == "__main__":
    os._exit(main())  # not sys.exit: a thread of the agent that still writes could turn a finished hand red
