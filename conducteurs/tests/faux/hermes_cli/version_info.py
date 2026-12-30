"""La version de la fausse bibliothèque, dite comme Hermes la dit ; `pyproject.toml`, à côté, en dit une autre."""

import json
from pathlib import Path
from types import SimpleNamespace


def get_version_info():
    scenario = json.loads((Path(__file__).parents[1] / "scenario.json").read_text(encoding="utf-8"))
    if scenario.get("casse") == "version":
        raise OSError("aucun tampon, aucun git")
    return SimpleNamespace(base_version="9.8.6", display_version=scenario.get("version", "9.8.7"))
