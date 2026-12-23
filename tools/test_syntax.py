#!/usr/bin/env python3
"""Exercise `sen syntax` and forced/disabled colour in an isolated HOME.

Usage: tools/test_syntax.py /path/to/sen

Covers:
- status/install/show/uninstall, including install idempotency
- nano include block and Vim asset contents
- coloured diagnostics with SENION_COLOR=always and plain output with
  NO_COLOR / SENION_COLOR=never
"""

import os
import pathlib
import subprocess
import sys
import tempfile

NANO_BEGIN = "# >>> senion syntax >>>"
NANO_END = "# <<< senion syntax <<<"


def run(sen, args, env, stdin=None, timeout=60):
    return subprocess.run(
        [sen, *args],
        input=stdin,
        capture_output=True,
        text=True,
        env=env,
        timeout=timeout,
    )


def expect(condition, message):
    if not condition:
        raise SystemExit(message)


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_syntax.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())
    base = pathlib.Path(tempfile.mkdtemp(prefix="senion-syntax-cli-"))
    home = base / "home"
    home.mkdir()
    env = {
        key: value
        for key, value in os.environ.items()
        if key not in {"XDG_CONFIG_HOME", "SENION_COLOR", "NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE"}
    }
    env["HOME"] = str(home)

    status = run(sen, ["syntax", "status"], env)
    expect(status.returncode == 0, f"syntax status failed: {status.stderr}")
    expect("not installed" in status.stdout, "fresh HOME should report not installed")

    nano = run(sen, ["syntax", "show", "nano"], env)
    expect(nano.returncode == 0, f"syntax show nano failed: {nano.stderr}")
    expect('syntax "senion"' in nano.stdout, "nano asset should define a syntax")
    expect("log|color|ansi|semver|fmt|stats" in nano.stdout, "nano asset should know new namespaces")

    vim = run(sen, ["syntax", "show", "vim"], env)
    expect(vim.returncode == 0, f"syntax show vim failed: {vim.stderr}")
    expect("senionComment" in vim.stdout, "Vim asset should highlight comments")
    ftdetect = run(sen, ["syntax", "show", "vim-ftdetect"], env)
    expect(ftdetect.returncode == 0, f"syntax show vim-ftdetect failed: {ftdetect.stderr}")
    expect("*.sen" in ftdetect.stdout, "Vim ftdetect should match *.sen")

    first = run(sen, ["syntax", "install"], env)
    expect(first.returncode == 0, f"syntax install failed: {first.stderr}")
    nanorc = home / ".nanorc"
    asset = home / ".config" / "senion" / "senion.nanorc"
    vim_syntax = home / ".vim" / "syntax" / "senion.vim"
    vim_ftdetect = home / ".vim" / "ftdetect" / "senion.vim"
    expect(asset.is_file(), f"missing {asset}")
    expect(vim_syntax.is_file(), f"missing {vim_syntax}")
    expect(vim_ftdetect.is_file(), f"missing {vim_ftdetect}")
    text = nanorc.read_text()
    expect(text.count(NANO_BEGIN) == 1 and text.count(NANO_END) == 1, "nanorc block is not balanced")
    expect(f'include "{asset}"' in text, "nanorc should include the installed asset")

    second = run(sen, ["syntax", "install"], env)
    expect(second.returncode == 0, f"second syntax install failed: {second.stderr}")
    text = nanorc.read_text()
    expect(text.count(NANO_BEGIN) == 1, "syntax install duplicated its nanorc block")
    expect(text.count(f'include "{asset}"') == 1, "syntax install duplicated the include line")

    status = run(sen, ["syntax", "status"], env)
    expect(status.returncode == 0, f"syntax status failed: {status.stderr}")
    expect(status.stdout.count("installed") >= 2, "status should report nano and vim installed")

    doctor = run(sen, ["doctor"], env)
    expect(doctor.returncode == 0, f"doctor failed: {doctor.stderr}")
    expect("syntax nano      installed" in doctor.stdout, "doctor should report nano syntax")
    expect("syntax vim       installed" in doctor.stdout, "doctor should report vim syntax")

    bad = base / "bad.sen"
    bad.write_text("fn main()\n    echo(\nend\n")
    colored = run(sen, ["check", str(bad)], {**env, "SENION_COLOR": "always"})
    expect(colored.returncode != 0, "bad.sen should fail to compile")
    expect("\x1b[" in colored.stderr, "SENION_COLOR=always should colour diagnostics")

    plain = run(sen, ["check", str(bad)], {**env, "NO_COLOR": "1"})
    expect(plain.returncode != 0, "bad.sen should still fail")
    expect("\x1b[" not in plain.stderr, "NO_COLOR should keep diagnostics plain")

    never = run(sen, ["check", str(bad)], {**env, "SENION_COLOR": "never"})
    expect("\x1b[" not in never.stderr, "SENION_COLOR=never should keep diagnostics plain")

    redirected = run(sen, ["check", str(bad)], env)
    expect("\x1b[" not in redirected.stderr, "redirected diagnostics should be plain")

    runtime_bad = base / "runtime.sen"
    runtime_bad.write_text("echo(1 / 0)\n")
    runtime_colored = run(sen, ["run", str(runtime_bad)], {**env, "SENION_COLOR": "always"})
    expect(runtime_colored.returncode != 0, "runtime.sen should fail")
    expect("\x1b[" in runtime_colored.stderr, "runtime errors should be coloured when forced")
    runtime_plain = run(sen, ["run", str(runtime_bad)], {**env, "NO_COLOR": "1"})
    expect("\x1b[" not in runtime_plain.stderr, "runtime errors should be plain with NO_COLOR")

    color_forced = run(
        sen, ["-e", 'echo(color.red("x"))'], {**env, "SENION_COLOR": "always"}
    )
    expect("\x1b[31mx\x1b[0m" in color_forced.stdout, "color.red should honour SENION_COLOR=always")
    color_plain = run(sen, ["-e", 'echo(color.red("x"))'], {**env, "NO_COLOR": "1"})
    expect(color_plain.stdout.strip() == "x", "color.red should be plain with NO_COLOR")

    log_forced = run(
        sen,
        ["-e", 'log.warn("hola", {n: 1}, {time: false})'],
        {**env, "SENION_COLOR": "always"},
    )
    expect("\x1b[" in log_forced.stderr and "hola" in log_forced.stderr and "=1" in log_forced.stderr, "log should colour stderr when forced")
    log_plain = run(
        sen,
        ["-e", 'log.warn("hola", {n: 1}, {time: false})'],
        {**env, "NO_COLOR": "1"},
    )
    expect(log_plain.stderr.strip() == "WARN  hola n=1", "log should be plain with NO_COLOR")

    removed = run(sen, ["syntax", "uninstall"], env)
    expect(removed.returncode == 0, f"syntax uninstall failed: {removed.stderr}")
    expect(not asset.exists(), "uninstall should remove the nano asset")
    expect(not vim_syntax.exists() and not vim_ftdetect.exists(), "uninstall should remove Vim files")
    text = nanorc.read_text() if nanorc.exists() else ""
    expect(NANO_BEGIN not in text and NANO_END not in text, "uninstall should remove its nanorc block")

    again = run(sen, ["syntax", "uninstall"], env)
    expect(again.returncode == 0, f"second syntax uninstall failed: {again.stderr}")
    expect("Nothing to remove" in again.stdout, "second uninstall should be a no-op")

    print("sintaxis y color: install/status/uninstall idempotentes y diagnósticos ok")


if __name__ == "__main__":
    main()
