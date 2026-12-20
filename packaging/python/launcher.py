"""Launch a native executable with its worker and media tools beside it."""

import os
import subprocess
import sys
from pathlib import Path


def _run(name):
    binary = Path(__file__).parent / (name + (".exe" if os.name == "nt" else ""))
    args = [str(binary), *sys.argv[1:]]
    if os.name == "nt":
        return subprocess.call(args)
    os.execv(binary, args)


def desktop():
    return _run("speech-translate")


def cli():
    return _run("stctl")
