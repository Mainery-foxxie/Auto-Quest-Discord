"""Let the helper recorder import the CLI without loading account credentials."""

import builtins
import io
import os

if os.environ.get("AUTO_QUEST_OFFLINE_RECORDING") == "1":
    _open = builtins.open

    def _offline_open(file, mode="r", *args, **kwargs):
        if isinstance(file, (str, bytes, os.PathLike)) and os.fsdecode(file).replace("\\", "/").split("/")[-1] == "config.json" and mode in ("r", "rt"):
            return io.StringIO('{"TOKENS":["offline-test"]}')
        return _open(file, mode, *args, **kwargs)

    builtins.open = _offline_open
