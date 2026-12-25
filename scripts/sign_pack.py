"""Sign a single UTF-8 Burnish manifest without rewriting its bytes."""

import argparse
import json
import subprocess
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("key", type=Path)
    args = parser.parse_args()
    data = args.manifest.read_bytes()
    payload = data.decode("utf-8")
    json.loads(payload)
    signature = subprocess.run(
        ["/usr/bin/openssl", "dgst", "-sha256", "-sign", str(args.key)],
        input=data,
        capture_output=True,
        check=True,
    ).stdout
    print(json.dumps({"payload": payload, "signature": signature.hex()}, ensure_ascii=False))


if __name__ == "__main__":
    main()
