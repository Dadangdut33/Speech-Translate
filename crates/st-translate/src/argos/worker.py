"""Local sentence translation. Speech Translate already splits input into cues."""
import json
import sys
from pathlib import Path

import ctranslate2
from argostranslate.package import Package

root = Path(sys.argv[1])
loaded = {}


def translate(pair, texts):
    if pair not in loaded:
        path = root / pair
        pkg = Package(path)
        if pair != f"{pkg.from_code}-{pkg.to_code}":
            raise ValueError("Language pack metadata does not match the selected direction")
        engine = ctranslate2.Translator(str(path / "model"), device="cpu", compute_type="auto")
        loaded[pair] = (pkg, engine)
    pkg, engine = loaded[pair]
    if not texts:
        return []
    ids = [i for i, text in enumerate(texts) if text.strip()]
    batch = [pkg.tokenizer.encode(texts[i]) for i in ids]
    prefix = [[pkg.target_prefix]] * len(batch) if pkg.target_prefix else None
    results = engine.translate_batch(batch, target_prefix=prefix, beam_size=4, max_batch_size=16)
    output = list(texts)
    for index, result in zip(ids, results, strict=True):
        value = pkg.tokenizer.decode(result.hypotheses[0])
        output[index] = value.removeprefix(pkg.target_prefix).strip()
    return output


for line in sys.stdin:
    try:
        request = json.loads(line)
        texts = request["texts"]
        route = request["route"]
        if route:
            loaded = {pair: model for pair, model in loaded.items() if pair in route}
        for pair in route:
            texts = translate(pair, texts)
        response = {"texts": texts}
    except Exception as exc:
        response = {"error": f"{type(exc).__name__}: {exc}"}
    print(json.dumps(response), flush=True)
