"""LocalSquad localization helper. Python 3.9+ with no third-party packages."""
import argparse
import json
import re
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "locales"
SOURCE = FOLDER / "en.json"


def object_once(pairs):
    values = {}
    for key, value in pairs:
        if key in values:
            raise ValueError(f"duplicate key {key!r}")
        values[key] = value
    return values


def tag(code):
    if len(code) > 35 or not re.fullmatch(r"[a-z]{2,3}(?:-[a-zA-Z0-9]{2,8})*", code):
        raise ValueError(f"invalid language tag {code!r}")
    if code in {"con", "aux", "prn", "nul"}:
        raise ValueError("reserved Windows filename")
    return code


def read(path):
    tag(path.stem)
    if path.suffix != ".json" or path.stat().st_size > 65536:
        raise ValueError("expected a .json file of at most 64 KiB")
    data = json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=object_once)
    if not isinstance(data, dict):
        raise ValueError("use a flat JSON object")
    for key, item in data.items():
        if not isinstance(item, str):
            raise ValueError(f"{key} must be a string")
        if len(item.encode()) > 2048 or any(
            unicodedata.category(c) == "Cc" or 0x202A <= ord(c) <= 0x202E
            or 0x2066 <= ord(c) <= 0x2069 for c in item
        ):
            raise ValueError(f"invalid length or control character in {key}")
    if not 0 < len(data.get("_name", "").strip()) or len(data["_name"]) > 48:
        raise ValueError("set _name to the local language name, up to 48 characters")
    return data


def write(path, data, mode):
    with path.open(mode, encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
        f.write("\n")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("command", choices=["new", "check", "sync"])
    cli.add_argument("code", nargs="?", help="language code such as it or pt-BR")
    cli.add_argument("name", nargs="?", help="native language name for new")
    args = cli.parse_args()
    base = read(SOURCE)
    target = FOLDER / (tag(args.code) + ".json") if args.code else None
    if args.command == "new":
        if not target or not args.name or not args.name.strip() or len(args.name) > 48:
            cli.error('example: new it "Italiano"')
        data = dict.fromkeys(base, "")
        data["_name"] = args.name
        write(target, data, "x")
        print(f"Created {target.name}. Compare with en.json and fill the blank values.")
        return 0
    if args.command == "sync":
        if not target or target == SOURCE:
            cli.error("specify a target other than en")
        data = read(target)
        missing = [k for k in base if k not in data]
        if missing:
            data.update(dict.fromkeys(missing, ""))
            write(target, data, "w")
        print(f"{target.name} added {len(missing)} blank keys. Existing values preserved.")
        return 0
    problems = False
    seen = set()
    for path in [target] if target else sorted(FOLDER.glob("*.json")):
        try:
            if path.stem.lower() in seen:
                raise ValueError("duplicate locale")
            seen.add(path.stem.lower())
            data = read(path)
            missing = [k for k in base if not data.get(k, "").strip()]
            extra = sorted(set(data) - set(base))
            if missing or extra:
                problems = True
                print(path.name, "missing or blank", missing, "unknown", extra)
            else:
                print(path.name, "OK", len(data), "entries")
        except (ValueError, OSError) as exc:
            print(path.name, exc, file=sys.stderr)
            problems = True
    return int(problems)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError) as error:
        sys.exit(str(error))
