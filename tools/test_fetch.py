#!/usr/bin/env python3
"""End-to-end tests for the hardened `fetch` client.

Covers credential stripping across origins, CR/LF rejection and HTTP proxy
support (absolute-form requests and CONNECT tunnels) without touching the
network: a Senion server handles redirects and a fake proxy answers.
"""

import functools
import json
import os
import pathlib
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
import time

SERVER = r'''
handler := fn(req)
    when req.path == "/headers" then
        return web.json({
            auth: req.headers.authorization ?? "",
            cookie: req.headers.cookie ?? ""
        })
    end
    when req.path == "/redirect" then
        return web.redirect(get(req.query, "to", "/"))
    end
    return web.not_found()
end
web.serve(@PORT@, handler, {host: "127.0.0.1", log: false})
'''

CLIENT = r'''
base := "http://127.0.0.1:@PORT@"
other := "http://127.0.0.1:@OTHER@"

# Credentials must not cross origins on redirect.
cross := fetch.get(base + "/redirect?to=" + other + "/headers", {
    headers: {Authorization: "Bearer secret", Cookie: "sid=1"}
})
assert(cross.ok)
d := json.decode(cross.body)
assert(d.auth == "")
assert(d.cookie == "")

# ... but they are kept within the same origin.
same := fetch.get(base + "/redirect?to=" + base + "/headers", {
    headers: {Authorization: "Bearer keep"}
})
assert(same.ok)
assert(json.decode(same.body).auth == "Bearer keep")

# CR/LF must never reach a header or the request line.
bad_header := attempt(fn()
    return fetch.get(base + "/headers", {headers: {"x": "a\nInjected: 1"}})
end)
assert(bad_header.ok == false)

bad_method := attempt(fn()
    return fetch.request("GET\r\nX: 1", base + "/headers")
end)
assert(bad_method.ok == false)

# Plain HTTP through a proxy uses an absolute-form request target.
proxied := fetch.get("http://example.com/x", {proxy: "http://127.0.0.1:@PROXY@"})
assert(proxied.ok)
assert(json.decode(proxied.body).request_line == "GET http://example.com/x HTTP/1.1")

# HTTPS through a proxy uses CONNECT; the fake proxy refuses it.
tunnel := fetch.get("https://example.com/", {proxy: "http://127.0.0.1:@PROXY@"})
assert(tunnel.ok == false)
assert(contains(tunnel.error, "CONNECT"))

# Duplicate response headers are preserved.
cookies := fetch.get("http://127.0.0.1:@COOKIE@/")
assert(cookies.ok)
assert(len(cookies.cookies) == 2)
assert(contains(cookies.cookies[0], "a=1"))
assert(contains(cookies.cookies[1], "b=2"))
assert(len(cookies.header_values["set-cookie"]) == 2)
assert(cookies.headers["set-cookie"] == cookies.cookies[1])
'''


class CookieHandler(socketserver.BaseRequestHandler):
    def handle(self):
        data = b""
        self.request.settimeout(5)
        while b"\r\n\r\n" not in data:
            chunk = self.request.recv(4096)
            if not chunk:
                return
            data += chunk
        self.request.sendall(
            b"HTTP/1.1 200 OK\r\n"
            b"Set-Cookie: a=1; Path=/\r\n"
            b"Set-Cookie: b=2; Path=/\r\n"
            b"Content-Length: 2\r\n"
            b"Connection: close\r\n\r\nok"
        )


class ProxyHandler(socketserver.BaseRequestHandler):
    def handle(self):
        data = b""
        self.request.settimeout(5)
        while b"\r\n\r\n" not in data:
            chunk = self.request.recv(4096)
            if not chunk:
                return
            data += chunk
        line = data.split(b"\r\n", 1)[0].decode("latin1")
        if line.startswith("CONNECT "):
            self.request.sendall(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n")
            return
        body = json.dumps({"request_line": line}).encode()
        response = (
            b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n"
            b"content-length: %d\r\nconnection: close\r\n\r\n" % len(body)
        )
        self.request.sendall(response + body)


class Proxy(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_ready(process, port):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"server exited with code {process.returncode}")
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
        raise SystemExit("usage: tools/test_fetch.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())

    port = free_port()
    other = free_port()
    proxy_port = free_port()
    cookie_port = free_port()

    proxy = Proxy(("127.0.0.1", proxy_port), ProxyHandler)
    proxy_thread = threading.Thread(target=proxy.serve_forever, daemon=True)
    proxy_thread.start()
    cookie = Proxy(("127.0.0.1", cookie_port), CookieHandler)
    cookie_thread = threading.Thread(target=cookie.serve_forever, daemon=True)
    cookie_thread.start()

    with tempfile.TemporaryDirectory(prefix="senion-fetch-") as temp:
        root = pathlib.Path(temp)
        server_script = root / "server.sen"
        other_script = root / "other.sen"
        client_script = root / "client.sen"
        server_script.write_text(SERVER.replace("@PORT@", str(port)))
        other_script.write_text(SERVER.replace("@PORT@", str(other)))
        client_script.write_text(
            CLIENT.replace("@PORT@", str(port))
            .replace("@OTHER@", str(other))
            .replace("@PROXY@", str(proxy_port))
            .replace("@COOKIE@", str(cookie_port))
        )

        server = subprocess.Popen(
            [sen, str(server_script)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        other_server = subprocess.Popen(
            [sen, str(other_script)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            wait_ready(server, port)
            wait_ready(other_server, other)
            result = subprocess.run(
                [sen, str(client_script)],
                capture_output=True,
                text=True,
                timeout=60,
            )
            if result.returncode:
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit(result.returncode)

            # NO_PROXY=* must bypass a broken proxy.
            env = dict(os.environ, HTTP_PROXY="http://127.0.0.1:9", NO_PROXY="*")
            bypass = subprocess.run(
                [
                    sen,
                    "-e",
                    f'assert(fetch.get("http://127.0.0.1:{port}/headers").ok)',
                ],
                capture_output=True,
                text=True,
                env=env,
                timeout=30,
            )
            if bypass.returncode:
                sys.stderr.write(bypass.stderr)
                raise SystemExit("NO_PROXY=* did not bypass the proxy")
        finally:
            stop(server)
            stop(other_server)
            proxy.shutdown()
            cookie.shutdown()
    print("fetch: credenciales, CR/LF y proxy: ok")


if __name__ == "__main__":
    main()
