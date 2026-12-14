#!/usr/bin/env python3
"""End-to-end test of `sen upgrade` against a local, signed release.

`sen upgrade` must download install.sh, verify the Ed25519 signature over
SHA256SUMS and the SHA-256 of the script before running it. The installer then
downloads the tarball and verifies it again from inside the shell script.
"""

import functools
import hashlib
import http.server
import os
import pathlib
import platform
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import threading

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent


def asset_name():
    system = platform.system().lower()
    if system == "darwin":
        system = "macos"
    elif not system.startswith("linux"):
        raise SystemExit(f"unsupported platform for this test: {platform.system()}")
    machine = {"amd64": "x86_64", "arm64": "aarch64"}.get(
        platform.machine(), platform.machine()
    )
    return f"senion-{system}-{machine}.tar.gz"


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def sha256(path):
    digest = hashlib.sha256()
    digest.update(path.read_bytes())
    return digest.hexdigest()


def write_checksums(root, names):
    lines = [f"{sha256(root / name)}  {name}" for name in names]
    (root / "SHA256SUMS").write_text("\n".join(lines) + "\n")


def sign_checksums(root, key):
    subprocess.run(
        [
            "openssl",
            "pkeyutl",
            "-sign",
            "-inkey",
            str(key),
            "-rawin",
            "-in",
            str(root / "SHA256SUMS"),
            "-out",
            str(root / "SHA256SUMS.ed25519"),
        ],
        check=True,
        capture_output=True,
    )


def run_upgrade(sen, base_url, dest, home):
    path_dir = home / "path"
    path_dir.mkdir(parents=True, exist_ok=True)
    link = path_dir / "sen"
    if not link.exists():
        link.symlink_to(sen)
    tmp = home / "tmp"
    tmp.mkdir(exist_ok=True)
    env = dict(
        os.environ,
        SENION_BASE_URL=base_url,
        SENION_INSTALL_DIR=str(dest),
        HOME=str(home),
        SHELL="/bin/bash",
        TMPDIR=str(tmp),
        PATH=f"{path_dir}:{os.environ.get('PATH', '')}",
    )
    env.pop("SENION_REQUIRE_SIGNATURE", None)
    return subprocess.run(
        [str(sen), "upgrade"],
        cwd=str(REPO_ROOT),
        env=env,
        capture_output=True,
        text=True,
        timeout=180,
    )


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_upgrade.py /path/to/sen")
    sen = pathlib.Path(sys.argv[1]).resolve()
    if not sen.exists():
        raise SystemExit(f"sen binary not found: {sen}")
    key_env = os.environ.get("SENION_TEST_SIGNING_KEY")
    if not key_env:
        raise SystemExit("SENION_TEST_SIGNING_KEY must point to the Ed25519 key")
    key = pathlib.Path(key_env).resolve()
    if not key.exists():
        raise SystemExit(f"signing key not found: {key}")

    name = asset_name()
    with tempfile.TemporaryDirectory(prefix="senion-upgrade-") as temp:
        root = pathlib.Path(temp)
        serve_dir = root / "serve"
        serve_dir.mkdir()
        stage_dir = root / "stage"
        stage_dir.mkdir()
        stage = stage_dir / "sen"
        shutil.copy2(sen, stage)
        with tarfile.open(serve_dir / name, "w:gz") as tar:
            tar.add(stage, arcname="sen")
        for script in ("install.sh", "install.ps1"):
            shutil.copy2(REPO_ROOT / script, serve_dir / script)
        files = [name, "install.sh", "install.ps1"]
        write_checksums(serve_dir, files)
        sign_checksums(serve_dir, key)

        port = free_port()
        handler = functools.partial(QuietHandler, directory=str(serve_dir))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        base_url = f"http://127.0.0.1:{port}"
        try:
            home = root / "home"
            home.mkdir()
            dest = root / "bin"
            good = run_upgrade(sen, base_url, dest, home)
            if good.returncode:
                sys.stdout.write(good.stdout)
                sys.stderr.write(good.stderr)
                raise SystemExit("sen upgrade failed on a valid signed release")
            if "release signature verified" not in good.stdout:
                raise SystemExit("sen upgrade did not verify the signature")
            installed = dest / "sen"
            if not installed.exists():
                raise SystemExit("sen upgrade did not install a binary")
            if subprocess.run([str(installed), "version"]).returncode:
                raise SystemExit("the upgraded binary does not run")

            # A tampered signature must stop the upgrade before install.sh runs.
            (serve_dir / "SHA256SUMS.ed25519").write_bytes(b"\0" * 64)
            bad_sig = run_upgrade(sen, base_url, root / "bin-bad-sig", root / "home2")
            if bad_sig.returncode == 0:
                raise SystemExit("sen upgrade accepted a bad signature")
            if "signature" not in bad_sig.stderr:
                sys.stderr.write(bad_sig.stderr)
                raise SystemExit("bad signature failed for the wrong reason")
            if (root / "bin-bad-sig" / "sen").exists():
                raise SystemExit("sen upgrade installed a binary after a bad signature")

            # A modified installer with valid checksums is rejected by hash.
            sign_checksums(serve_dir, key)
            with open(serve_dir / "install.sh", "a", encoding="utf-8") as script:
                script.write("\n# tampered\n")
            bad_hash = run_upgrade(sen, base_url, root / "bin-bad-hash", root / "home3")
            if bad_hash.returncode == 0:
                raise SystemExit("sen upgrade accepted a tampered install.sh")
            if "SHA-256 mismatch" not in bad_hash.stderr:
                sys.stderr.write(bad_hash.stderr)
                raise SystemExit("bad install.sh hash failed for the wrong reason")
        finally:
            server.shutdown()
    print("sen upgrade: firma Ed25519, SHA-256 e instalación: ok")


if __name__ == "__main__":
    main()
