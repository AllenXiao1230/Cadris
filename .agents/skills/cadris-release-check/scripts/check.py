"""Read versions locally. With --published, stream the matching public GitHub assets."""
import argparse
import hashlib
import json
import re
import tomllib
from pathlib import Path
from urllib.parse import quote
from urllib.request import urlopen

REPO = "AllenXiao1230/Cadris"


def local_version():
    versions = {}
    for path in ("package.json", "src-tauri/tauri.conf.json"):
        versions[path] = json.loads(Path(path).read_text("utf-8"))["version"]
    cargo = tomllib.loads(Path("src-tauri/Cargo.toml").read_text("utf-8"))
    versions["Cargo.toml"] = cargo["package"]["version"]
    packages = tomllib.loads(Path("src-tauri/Cargo.lock").read_text("utf-8"))["package"]
    locked = [p["version"] for p in packages if p["name"] == cargo["package"]["name"] and "source" not in p]
    if len(locked) != 1:
        raise ValueError("Expected one local Cadris package in Cargo.lock")
    versions["Cargo.lock"] = locked[0]
    if len(set(versions.values())) != 1:
        raise ValueError(f"Version mismatch: {versions}")
    return versions["package.json"]


def checksums(data):
    entries = {}
    for line in data.splitlines():
        match = re.fullmatch(r"([0-9a-fA-F]{64}) [ *]([^/\\]+)", line)
        if not match or match[2] in entries:
            raise ValueError(f"Invalid or duplicate SHA256SUMS entry: {line!r}")
        entries[match[2]] = match[1].lower()
    return entries


def published(version):
    tag = "v" + version
    api = f"https://api.github.com/repos/{REPO}/releases/tags/{quote(tag, safe='')}"
    with urlopen(api, timeout=30) as response:
        release = json.load(response)
    if release["tag_name"] != tag or release["draft"]:
        raise ValueError("Unexpected release tag or draft")
    assets = {a["name"]: a for a in release["assets"]}
    manifest = assets.pop("SHA256SUMS.txt")
    with urlopen(manifest["browser_download_url"], timeout=30) as response:
        hashes = checksums(response.read().decode("utf-8"))
    suffixes = ("aarch64.dmg", "aarch64.app.tar.gz", "x64-setup.exe",
                "x64_en-US.msi", "amd64.AppImage", "amd64.deb")
    required = {f"Cadris_{version}_{suffix}" for suffix in suffixes}
    if required - assets.keys():
        raise ValueError(f"Missing packages: {sorted(required - assets.keys())}")
    if hashes.keys() != assets.keys():
        raise ValueError(f"Manifest differs from assets: {sorted(hashes.keys() ^ assets.keys())}")
    for name, asset in sorted(assets.items()):
        with urlopen(asset["browser_download_url"], timeout=90) as response:
            digest = hashlib.file_digest(response, "sha256").hexdigest()
        if hashes[name] != digest or asset.get("digest") not in (None, "sha256:" + digest):
            raise ValueError("SHA-256 mismatch: " + name)
        print("SHA-256 OK", name)
    print("Updater manifest present:", "latest.json" in assets)
    print("Signature files:", sum(n.endswith(".sig") for n in assets))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--published", action="store_true", help="Download to memory in chunks for hashing")
    args = parser.parse_args()
    version = local_version()
    print("Local versions agree:", version)
    if args.published:
        published(version)
