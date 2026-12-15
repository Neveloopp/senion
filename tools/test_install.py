#!/usr/bin/env python3
"""End-to-end test of install.sh: signature, SHA-256, install and uninstall.

It builds a release-like tarball from the given `sen` binary, serves it from a
local HTTP server and points the installer at it with `SENION_BASE_URL`, so the
whole path runs offline.

When `SENION_TEST_SIGNING_KEY` points to the Ed25519 private key, SHA256SUMS is
signed and the installer must verify the signature before trusting the hashes.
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


def run_installer(server_url, dest, home, require_signature=False):
    env = dict(
        os.environ,
        SENION_BASE_URL=server_url,
        SENION_INSTALL_DIR=str(dest),
        HOME=str(home),
        SHELL="/bin/bash",
    )
    env.pop("SENION_BIN", None)
    if require_signature:
        env["SENION_REQUIRE_SIGNATURE"] = "1"
    else:
        env.pop("SENION_REQUIRE_SIGNATURE", None)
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
    key = os.environ.get("SENION_TEST_SIGNING_KEY")
    key = pathlib.Path(key).resolve() if key else None
    if key and not key.exists():
        raise SystemExit(f"signing key not found: {key}")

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
        for script in ("install.sh", "install.ps1"):
            shutil.copy2(REPO_ROOT / script, serve_dir / script)
        files = [name, "install.sh", "install.ps1"]
        write_checksums(serve_dir, files)
        if key:
            sign_checksums(serve_dir, key)

        port = free_port()
        handler = functools.partial(QuietHandler, directory=str(serve_dir))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        base_url = f"http://127.0.0.1:{port}"
        try:
            result = run_installer(base_url, dest, home, require_signature=key is not None)
            if result.returncode:
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit("installation failed")
            if key and "release signature verified" not in result.stdout:
                raise SystemExit("installer did not verify the release signature")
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

            # A tampered checksum must stop the installation, even with a
            # freshly signed file: the hash itself no longer matches.
            (serve_dir / "SHA256SUMS").write_text(f"{'0' * 64}  {name}\n")
            if key:
                sign_checksums(serve_dir, key)
            broken = run_installer(base_url, dest, home)
            if broken.returncode == 0:
                raise SystemExit("installer accepted a bad SHA-256")
            if "SHA-256 mismatch" not in broken.stderr:
                sys.stderr.write(broken.stderr)
                raise SystemExit("bad SHA-256 failed for the wrong reason")

            if key:
                # A modified checksum file with the old signature is rejected
                # before any hash is trusted.
                write_checksums(serve_dir, files)
                (serve_dir / "SHA256SUMS").write_text(
                    (serve_dir / "SHA256SUMS").read_text() + "0" * 64 + "  extra\n"
                )
                forged = run_installer(base_url, dest, home)
                if forged.returncode == 0:
                    raise SystemExit("installer accepted a forged signature")
                if "signature" not in forged.stderr:
                    sys.stderr.write(forged.stderr)
                    raise SystemExit("bad signature failed for the wrong reason")

            # Missing signature is fatal when the caller requires one.
            write_checksums(serve_dir, files)
            if key:
                sign_checksums(serve_dir, key)
            (serve_dir / "SHA256SUMS.ed25519").unlink(missing_ok=True)
            missing = run_installer(base_url, dest, home, require_signature=True)
            if missing.returncode == 0:
                raise SystemExit("installer accepted a release without a signature")
            if "signature" not in missing.stderr:
                sys.stderr.write(missing.stderr)
                raise SystemExit("missing signature failed for the wrong reason")
        finally:
            server.shutdown()
    mode = "firma Ed25519, " if key else ""
    print(f"install.sh: {mode}SHA-256, instalación y desinstalación: ok")


if __name__ == "__main__":
    main()
