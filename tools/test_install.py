#!/usr/bin/env python3
"""End-to-end test of install.sh: download, SHA-256 check, install and uninstall.

It builds a release-like tarball from the given `sen` binary, serves it from a
local HTTP server and points the installer at it with `SENION_BASE_URL`, so the
whole path runs offline.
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

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
MARKER = "# >>> senion >>>"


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


def write_checksums(root, name, digest):
    (root / "SHA256SUMS").write_text(f"{digest}  {name}\n")


def run_installer(server_url, dest, home):
    env = dict(
        os.environ,
        SENION_BASE_URL=server_url,
        SENION_INSTALL_DIR=str(dest),
        HOME=str(home),
        SHELL="/bin/bash",
    )
    env.pop("SENION_BIN", None)
    return subprocess.run(
        ["sh", str(REPO_ROOT / "install.sh")],
        cwd=str(REPO_ROOT),
        env=env,
        capture_output=True,
        text=True,
        timeout=120,
    )


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_install.py /path/to/sen")
    sen = pathlib.Path(sys.argv[1]).resolve()
    if not sen.exists():
        raise SystemExit(f"sen binary not found: {sen}")

    name = asset_name()
    with tempfile.TemporaryDirectory(prefix="senion-install-") as temp:
        root = pathlib.Path(temp)
        serve_dir = root / "serve"
        serve_dir.mkdir()
        home = root / "home"
        dest = root / "bin"

        # Build an asset that looks like the release tarball.
        stage_dir = root / "stage"
        stage_dir.mkdir()
        stage = stage_dir / "sen"
        shutil.copy2(sen, stage)
        archive = serve_dir / name
        with tarfile.open(archive, "w:gz") as tar:
            tar.add(stage, arcname="sen")
        digest = sha256(archive)
        write_checksums(serve_dir, name, digest)

        port = free_port()
        handler = functools.partial(QuietHandler, directory=str(serve_dir))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
        import threading

        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        base_url = f"http://127.0.0.1:{port}"
        try:
            result = run_installer(base_url, dest, home)
            if result.returncode:
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit("installation failed")
            installed = dest / "sen"
            if not installed.exists():
                raise SystemExit("installer did not create the binary")
            version = subprocess.run(
                [str(installed), "version"], capture_output=True, text=True
            )
            if version.returncode:
                raise SystemExit("installed binary does not run")

            profile = home / ".bashrc"
            if not profile.exists() or MARKER not in profile.read_text():
                raise SystemExit("installer did not add the PATH block")

            uninstall = subprocess.run(
                [str(installed), "uninstall"],
                capture_output=True,
                text=True,
                env=dict(os.environ, HOME=str(home), SHELL="/bin/bash"),
            )
            if uninstall.returncode:
                sys.stderr.write(uninstall.stderr)
                raise SystemExit("uninstall failed")
            if installed.exists():
                raise SystemExit("uninstall did not remove the binary")
            if profile.exists() and MARKER in profile.read_text():
                raise SystemExit("uninstall did not strip the PATH block")

            # A tampered checksum must stop the installation.
            write_checksums(serve_dir, name, "0" * 64)
            broken = run_installer(base_url, dest, home)
            if broken.returncode == 0:
                raise SystemExit("installer accepted a bad SHA-256")
        finally:
            server.shutdown()
    print("install.sh: descarga, SHA-256, instalación y desinstalación: ok")


if __name__ == "__main__":
    main()
