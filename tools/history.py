"""Look up Rush issues and pull requests in the offline split snapshot."""
import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("query", help="number or case-insensitive phrase")
    parser.add_argument("--full", action="store_true", help="include bodies and comments")
    args = parser.parse_args()
    query = args.query.casefold()
    matched = 0
    for path in sorted((Path(__file__).resolve().parents[1] / "docs/history").glob("*.jsonl")):
        for line in path.read_text().split("\n"):
            if not line:
                continue
            item = json.loads(line)
            if query.isdecimal():
                if item["number"] != int(query):
                    continue
            elif query not in line.casefold():
                continue
            matched += 1
            print(f"#{item['number']}  {item['title']}  {item['url']}")
            if args.full or query.isdecimal():
                for part in [item, *item["comments"]]:
                    text = "".join(c if c.isprintable() or c in "\n\t" else " " for c in part["body"])
                    print(f"\n{part['date']}  {part['author']}  {part['url']}\n{text}")
    if not matched:
        raise SystemExit("No matching Rush issue or pull request")


if __name__ == "__main__":
    main()
