#!/usr/bin/env python3
"""Local end-to-end smoke test for binary HTTP and multipart forms."""

import pathlib
import socket
import ssl
import subprocess
import sys
import tempfile
import time

SERVER = r'''
handler := fn(req)
    when req.path == "/bytes" then
        return web.bytes(bytes([0, 255, 10]), 200, "application/octet-stream")
    end
    when req.path == "/large" then
        return web.bytes(bytes([0, 255, 10, 128]) * 50000)
    end
    when req.path == "/echo" then
        return web.bytes(req.body_bytes)
    end
    when req.path == "/json" then
        return web.json({saludo: "hola", n: 42})
    end
    when req.path == "/upload" then
        file := req.files.archivo ?? {}
        return web.json({
            nombre: req.form.nombre ?? "",
            filename: file.filename ?? "",
            content_type: file.content_type ?? "",
            size: file.size ?? 0,
            hex: bin.to_hex(file.data ?? bytes())
        })
    end
    return web.not_found()
end
web.serve(@PORT@, handler, {host: "127.0.0.1", log: false, max_body: 1024})
'''

COMPOSED = r'''
files := web.static("@ROOT@")
web.serve(@PORT@, fn(req)
    when req.path == "/api/saludo" then
        return web.json({saludo: "hola"})
    end
    return files(req)
end, {host: "127.0.0.1", log: false})
'''

CLIENT = r'''
url := "http://127.0.0.1:@PORT@"
r := http.get_bytes(url + "/bytes")
assert(r.ok)
assert(type_of(r.body) == "bytes")
assert(bin.to_hex(r.body) == "00ff0a")

sent := bytes([0, 128, 255, 65])
echoed := http.post_bytes(url + "/echo", sent)
assert(echoed.ok)
assert(echoed.body == sent)

ruta := path.join(fs.temp_dir(), "senion-download-" + rand.token(8) + ".bin")
dl := http.download(url + "/large", ruta)
assert(dl.ok)
assert(dl.size == 200000)
assert(dl.path == ruta)
assert(fs.size(ruta) == 200000)
assert(fs.read_bytes(ruta) == bytes([0, 255, 10, 128]) * 50000)
fs.remove(ruta)

up := http.post_multipart(url + "/upload", {nombre: "Ana"}, {
    archivo: {filename: "saludo.bin", data: bytes([0, 1, 255])}
})
assert(up.ok)
parsed := json.decode(up.body)
assert(parsed.nombre == "Ana")
assert(parsed.filename == "saludo.bin")
assert(parsed.size == 3)
assert(parsed.hex == "0001ff")

static := http.get_bytes("http://127.0.0.1:@STATIC_PORT@/x.bin")
assert(static.ok)
assert(static.body == bytes([0, 1, 255, 16]))
assert(static.headers["content-type"] == "application/octet-stream")

fr := fetch.get(url + "/bytes")
assert(fr.ok)
assert(fr.body_bytes == bytes([0, 255, 10]))
assert(fr.url == url + "/bytes")

fp := fetch.post(url + "/echo", "hola")
assert(fp.ok)
assert(fp.body == "hola")

fj := fetch.get_json(url + "/json")
assert(fj.saludo == "hola")
assert(fj.n == 42)

fmiss := fetch.get(url + "/no-existe")
assert(fmiss.status == 404)
assert(fmiss.ok == false)
'''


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


def raw_status(host, port, target):
    request = f"GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n".encode()
    return raw_status_bytes(host, port, request)


def raw_status_bytes(host, port, request):
    status, _ = raw_response(host, port, request)
    return status


def raw_response(host, port, request):
    with socket.create_connection((host, port), timeout=5) as sock:
        sock.sendall(request)
        data = b""
        while True:
            chunk = sock.recv(4096)
            if not chunk:
                break
            data += chunk
    head, _, body = data.partition(b"\r\n\r\n")
    return int(head.split(b" ", 2)[1]), body


def read_http_response(file):
    status = int(file.readline().split(b" ", 2)[1])
    headers = {}
    while True:
        line = file.readline()
        if line in (b"\r\n", b"\n", b""):
            break
        key, _, value = line.decode().partition(":")
        headers[key.strip().lower()] = value.strip()
    body = file.read(int(headers.get("content-length", "0")))
    return status, headers, body


def check_keep_alive(port):
    with socket.create_connection(("127.0.0.1", port), timeout=15) as sock:
        file = sock.makefile("rb")
        sock.sendall(b"GET /json HTTP/1.1\r\nHost: x\r\n\r\n")
        status, headers, body = read_http_response(file)
        assert status == 200 and headers["connection"] == "keep-alive"
        assert b"saludo" in body
        sock.sendall(b"GET /bytes HTTP/1.1\r\nHost: x\r\n\r\n")
        status, headers, body = read_http_response(file)
        assert status == 200 and body == bytes([0, 255, 10])
        sock.sendall(b"GET /json HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        status, headers, _ = read_http_response(file)
        assert status == 200 and headers["connection"] == "close"
        assert sock.recv(1) == b""
    # Two pipelined requests in a single write, no waiting in between.
    with socket.create_connection(("127.0.0.1", port), timeout=15) as sock:
        file = sock.makefile("rb")
        sock.sendall(
            b"GET /json HTTP/1.1\r\nHost: x\r\n\r\n"
            b"GET /bytes HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        )
        assert read_http_response(file)[0] == 200
        status, _, body = read_http_response(file)
        assert status == 200 and body == bytes([0, 255, 10])
    # HTTP/1.0 closes unless the client asks for keep-alive.
    with socket.create_connection(("127.0.0.1", port), timeout=15) as sock:
        file = sock.makefile("rb")
        sock.sendall(b"GET /json HTTP/1.0\r\n\r\n")
        assert read_http_response(file)[1]["connection"] == "close"
    with socket.create_connection(("127.0.0.1", port), timeout=15) as sock:
        file = sock.makefile("rb")
        sock.sendall(b"GET /json HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
        assert read_http_response(file)[1]["connection"] == "keep-alive"
        sock.sendall(b"GET /bytes HTTP/1.0\r\nConnection: close\r\n\r\n")
        status, _, body = read_http_response(file)
        assert status == 200 and body == bytes([0, 255, 10])


TLS_SERVER = r'''
handler := fn(req)
    return web.json({seguro: true})
end
web.serve(@PORT@, handler, {host: "127.0.0.1", log: false, tls: {cert: "@CERT@", key: "@KEY@"}})
'''


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_http.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())
    port = free_port()
    static_port = free_port()
    composed_port = free_port()
    tls_port = free_port()
    with tempfile.TemporaryDirectory(prefix="senion-http-") as temp:
        root = pathlib.Path(temp)
        (root / "x.bin").write_bytes(bytes([0, 1, 255, 16]))
        outside = root.parent / "senion-outside.txt"
        outside.write_text("secret")
        has_symlink = False
        try:
            (root / "link.txt").symlink_to(outside)
            has_symlink = True
        except OSError:
            pass
        (root / "server.sen").write_text(SERVER.replace("@PORT@", str(port)))
        (root / "static.sen").write_text(
            f'web.serve_static({static_port}, "{root}", '
            '{host: "127.0.0.1", log: false})\n'
        )
        (root / "client.sen").write_text(
            CLIENT.replace("@PORT@", str(port)).replace("@STATIC_PORT@", str(static_port))
        )
        subprocess.run(
            [
                "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                "-keyout", str(root / "key.pem"), "-out", str(root / "cert.pem"),
                "-days", "1", "-subj", "/CN=localhost",
            ],
            check=True,
            capture_output=True,
        )
        (root / "tls.sen").write_text(
            TLS_SERVER.replace("@PORT@", str(tls_port))
            .replace("@CERT@", str(root / "cert.pem"))
            .replace("@KEY@", str(root / "key.pem"))
        )
        (root / "composed.sen").write_text(
            COMPOSED.replace("@PORT@", str(composed_port)).replace("@ROOT@", str(root))
        )
        server = subprocess.Popen(
            [sen, str(root / "server.sen")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        static = subprocess.Popen(
            [sen, str(root / "static.sen")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        composed = subprocess.Popen(
            [sen, str(root / "composed.sen")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        tls_server = subprocess.Popen(
            [sen, str(root / "tls.sen")],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            wait_ready(server, port)
            wait_ready(static, static_port)
            wait_ready(composed, composed_port)
            wait_ready(tls_server, tls_port)
            negative = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: -1\r\n"
                b"Connection: close\r\n\r\n"
            )
            assert raw_status_bytes("127.0.0.1", port, negative) == 400
            duplicate = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n"
                b"Content-Length: 4\r\nConnection: close\r\n\r\nabc"
            )
            assert raw_status_bytes("127.0.0.1", port, duplicate) == 400
            smuggled = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n"
                b"Transfer-Encoding: chunked\r\nConnection: close\r\n\r\nabc"
            )
            assert raw_status_bytes("127.0.0.1", port, smuggled) == 400
            oversized = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 20971520\r\n"
                b"Connection: close\r\n\r\n"
            )
            assert raw_status_bytes("127.0.0.1", port, oversized) == 413
            oversized_chunked = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n"
                b"Connection: close\r\n\r\n801\r\n" + b"x" * 2049 + b"\r\n0\r\n\r\n"
            )
            assert raw_status_bytes("127.0.0.1", port, oversized_chunked) == 413
            chunked = (
                b"POST /echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n"
                b"Connection: close\r\n\r\n"
                b"5\r\nhola!\r\n0\r\n\r\n"
            )
            status, body = raw_response("127.0.0.1", port, chunked)
            assert status == 200 and body == b"hola!"
            absolute = (
                b"GET http://example.com/json HTTP/1.1\r\nHost: x\r\n"
                b"Connection: close\r\n\r\n"
            )
            status, body = raw_response("127.0.0.1", port, absolute)
            assert status == 200 and b"saludo" in body
            result = subprocess.run(
                [sen, str(root / "client.sen")],
                capture_output=True,
                text=True,
                timeout=30,
            )
            if result.returncode:
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit(result.returncode)
            assert raw_status("127.0.0.1", static_port, "/x.bin") == 200
            assert raw_status("127.0.0.1", static_port, "/../secret.txt") == 404
            assert raw_status("127.0.0.1", static_port, "/nope.bin") == 404
            if has_symlink:
                assert raw_status("127.0.0.1", static_port, "/link.txt") == 404
            # web.static composes with API routes on the same server.
            assert raw_status("127.0.0.1", composed_port, "/api/saludo") == 200
            status, body = raw_response(
                "127.0.0.1",
                composed_port,
                b"GET /x.bin HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
            )
            assert status == 200 and body == bytes([0, 1, 255, 16])
            assert raw_status("127.0.0.1", composed_port, "/nope.bin") == 404
            check_keep_alive(port)
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            with socket.create_connection(("127.0.0.1", tls_port), timeout=15) as plain:
                with context.wrap_socket(plain, server_hostname="localhost") as tls:
                    tls.sendall(
                        b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
                    )
                    data = b""
                    while True:
                        chunk = tls.recv(4096)
                        if not chunk:
                            break
                        data += chunk
            assert data.startswith(b"HTTP/1.1 200") and b"seguro" in data
        finally:
            stop(server)
            stop(static)
            stop(composed)
            stop(tls_server)
    print("HTTP binario, multipart, keep-alive y TLS: ok")


if __name__ == "__main__":
    main()
