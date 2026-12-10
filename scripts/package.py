"""Build an unsigned local-install package; no credential/config directories included."""
from pathlib import Path
import hashlib
import json
import zipfile
try:
    import tomllib
except ImportError:
    import tomli as tomllib

ROOT = Path(__file__).resolve().parent.parent
manifest = tomllib.loads((ROOT / "plugin.toml").read_text())
cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
assert manifest["version"] == cargo["package"]["version"], "version mismatch"
assert manifest["engines"]["openidea"] == "^1.21"
assert len({c["id"] for c in manifest["contributes"]["commands"]}) == len(manifest["contributes"]["commands"])
assert all(m["command"] in {c["id"] for c in manifest["contributes"]["commands"]} for m in manifest["contributes"]["menus"])

# Marketplace notes and the packaged history must stay identical.
assert manifest["change-notes"].strip() == (ROOT / "CHANGELOG.md").read_text().split("\n\n", 1)[1].strip(), "release notes mismatch"

# Verify that the SDK source and WIT still match the pinned upstream release.
sdk = ROOT / "vendor/openidea-plugin"
for item in json.loads((sdk / "UPSTREAM.json").read_text())["files"]:
    data = (sdk / item["path"]).read_bytes()
    digest = hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()
    assert digest == item["git_blob_sha1"], f"SDK drift: {item['path']}"

files = {
    "plugin.toml": ROOT / "plugin.toml",
    "ui/settings.html": ROOT / "ui/settings.html",
    "dist/plugin.wasm": ROOT / "dist/plugin.wasm",
    "README.md": ROOT / "README.md",
    "CHANGELOG.md": ROOT / "CHANGELOG.md",
    "docs/适配方案.md": ROOT / "docs/适配方案.md",
    "docs/适配验证.md": ROOT / "docs/适配验证.md",
    "LICENSE": ROOT / "LICENSE",
    "NOTICE": ROOT / "NOTICE",
    "assets/icons/commit-auto-vector.svg": ROOT / "assets/icons/commit-auto-vector.svg",
    "OPENIDEA-SDK-LICENSE": sdk / "LICENSE",
}
files.update({str(path.relative_to(ROOT)): path for path in (ROOT / "locales").glob("*.json")})
files.update({str(path.relative_to(ROOT)): path for path in (ROOT / "docs/screenshots").glob("*.png")})
# Every manifest icon must be present and fit the host's package-icon bound.
icons = [manifest["icon"], *(v["icon"] for v in manifest["contributes"]["views"]),
         *(c["icon"] for c in manifest["contributes"]["commands"] if c.get("icon", "").endswith(".svg"))]
assert all(icon in files and files[icon].stat().st_size <= 16 * 1024 for icon in icons)
target = ROOT / "dist" / f"{manifest['id']}-{manifest['version']}.oiplugin"
with zipfile.ZipFile(target, "w", compression=zipfile.ZIP_DEFLATED) as archive:
    for name, path in sorted(files.items()):
        info = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        info.external_attr = 0o100644 << 16
        archive.writestr(info, path.read_bytes())
with zipfile.ZipFile(target) as archive:
    assert archive.testzip() is None
    assert set(archive.namelist()) == set(files)
digest = hashlib.sha256(target.read_bytes()).hexdigest()
target.with_suffix(target.suffix + ".sha256").write_text(f"{digest}  {target.name}\n")
print(f"PASS: SDK source hashes, manifest references and package allowlist ({len(files)} files)")
print(f"Package: {target} ({target.stat().st_size} bytes)")
print(f"SHA256: {digest}")
