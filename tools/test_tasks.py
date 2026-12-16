#!/usr/bin/env python3
"""Prove that a WebSocket worker and web.serve make progress concurrently."""

import json
import pathlib
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

import test_ws

WORKER = r'''
fn main()
    canal := args()[0]
    id := ws.connect(args()[1])
    ws.send(id, "desde-worker")
    mensaje := ws.recv(id)
    tasks.send(canal, mensaje.text)
    ws.close(id, 1000)
    return "worker-ok"
end
'''

MAIN = r'''
canal := "tasks-ws-http"
tasks.channel(canal, 1)
worker := tasks.spawn("worker.sen", [canal, "ws://127.0.0.1:@WS_PORT@/"])
web.serve(@HTTP_PORT@, fn(req)
    when req.path == "/evento" then
        evento := tasks.recv(canal, 10000)
        resultado := tasks.join(worker, 10000)
        return web.json({evento: evento, worker: resultado})
    end
    return web.not_found()
end, {host: "127.0.0.1", log: false})
'''


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_ready(process, port):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if process.poll() is not None:
            out, err = process.communicate()
            raise RuntimeError(f"server exited with code {process.returncode}: {out}\n{err}")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return
        except OSError:
            time.sleep(0.05)
    raise RuntimeError("server did not start in time")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=3)


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_tasks.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())

    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    ws_port = listener.getsockname()[1]
    ws_server = threading.Thread(target=test_ws.serve, args=(listener,), daemon=True)
    ws_server.start()
    http_port = free_port()

    with tempfile.TemporaryDirectory(prefix="senion-tasks-") as temp:
        root = pathlib.Path(temp)
        (root / "worker.sen").write_text(WORKER)
        (root / "main.sen").write_text(
            MAIN.replace("@WS_PORT@", str(ws_port)).replace("@HTTP_PORT@", str(http_port))
        )
        process = subprocess.Popen(
            [sen, str(root / "main.sen")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            wait_ready(process, http_port)
            with urllib.request.urlopen(
                f"http://127.0.0.1:{http_port}/evento", timeout=20
            ) as response:
                payload = json.load(response)
            assert payload == {"evento": "desde-worker", "worker": "worker-ok"}, payload
        except Exception:
            stop(process)
            out, err = process.communicate()
            sys.stdout.write(out)
            sys.stderr.write(err)
            raise
        stop(process)

    ws_server.join(timeout=5)
    print("tareas: WebSocket y HTTP simultáneos, canal y join: ok")


if __name__ == "__main__":
    main()
