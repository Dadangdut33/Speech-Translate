"""Reject incompatible package readers before activating the staged venv."""
import sys
from importlib.metadata import version

import ctranslate2
import sacremoses
import sentencepiece
from argostranslate.package import Package
from argostranslate.tokenizer import BPETokenizer, SentencePieceTokenizer

if version("argostranslate") != sys.argv[1]:
    raise RuntimeError("Unexpected Argos Translate version")
for tokenizer in (BPETokenizer, SentencePieceTokenizer):
    if not all(callable(getattr(tokenizer, method, None)) for method in ("encode", "decode")):
        raise RuntimeError("This Argos tokenizer is incompatible with Speech Translate")
