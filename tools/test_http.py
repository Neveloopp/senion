#!/usr/bin/env python3
"""Local end-to-end smoke test for binary HTTP and multipart forms."""

import gzip
import hashlib
import json
import os
import pathlib
import socket
import socketserver
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import zlib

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
    when req.path == "/method" then
        return web.json({method: req.method})
    end
    when req.path == "/auth" then
        return web.json({auth: req.headers.authorization ?? ""})
    end
    when req.path == "/query" then
        return web.json(req.query)
    end
    when req.path == "/redirect307" then
        return web.redirect("/echo", 307)
    end
    when req.path == "/redirect303" then
        return web.redirect("/method", 303)
    end
    when req.path == "/form" then
        return web.json({
            cuerpo: req.body,
            tipo: get(req.headers, "content-type", "")
        })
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

BIG_SERVER = r'''
handler := fn(req)
    when req.path == "/big" then
        return web.bytes(bytes([0, 1, 2, 255]) * 750000)
    end
    when req.path == "/upload" then
        file := req.files.archivo ?? {}
        return web.json({
            size: file.size ?? 0,
            filename: file.filename ?? "",
            sha256: crypto.sha256(file.data ?? bytes())
        })
    end
    return web.not_found()
end
web.serve(@PORT@, handler, {host: "127.0.0.1", log: false, max_body: 8 * 1024 * 1024})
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
big := "http://127.0.0.1:@BIG_PORT@"
r := http.get_bytes(url + "/bytes")
assert(r.ok)
assert(type_of(r.body) == "bytes")
assert(bin.to_hex(r.body) == "00ff0a")

sent := bytes([0, 128, 255, 65])
echoed := http.post_bytes(url + "/echo", sent)
assert(echoed.ok)
assert(echoed.body == sent)

# Todos los métodos y tipos de cuerpo, sin curl en PATH.
assert(http.put(url + "/echo", "put").body == "put")
assert(http.patch(url + "/echo", "patch").body == "patch")
assert(json.decode(http.delete(url + "/method").body).method == "DELETE")
assert(http.head(url + "/json").body == "")
assert(http.head(url + "/json").headers["content-type"] != nil)
assert(json.decode(http.options(url + "/method").body).method == "OPTIONS")
assert(http.put_json(url + "/echo", {a: 1}).a == 1)
assert(http.patch_json(url + "/echo", [1, 2]) == [1, 2])
assert(http.delete_json(url + "/json").saludo == "hola")

generic := fetch.request("PUT", url + "/echo", {body: "generico", headers: {"content-type": "text/plain"}})
assert(generic.ok and generic.body == "generico")
assert(fetch.put(url + "/echo", "fput").body == "fput")
assert(fetch.patch(url + "/echo", "fpatch").body == "fpatch")
assert(json.decode(fetch.options(url + "/method").body).method == "OPTIONS")
assert(fetch.put_json(url + "/echo", {b: 2}).b == 2)
assert(fetch.patch_json(url + "/echo", {c: 3}).c == 3)
assert(fetch.delete_json(url + "/json").n == 42)
fb := fetch.get_bytes(url + "/bytes")
assert(type_of(fb.body) == "bytes" and bin.to_hex(fb.body) == "00ff0a")
assert(fetch.post_bytes(url + "/echo", sent).body == sent)
assert(fetch.put_bytes(url + "/echo", sent).body == sent)
assert(fetch.patch_bytes(url + "/echo", sent).body == sent)

query := json.decode(http.get(url + "/query", {query: {q: "hola mundo", n: 2}}).body)
assert(query.q == "hola mundo" and query.n == "2")

form := json.decode(http.post_form(url + "/form", {nombre: "Ana"}).body)
assert(form.cuerpo == "nombre=Ana" and contains(form.tipo, "application/x-www-form-urlencoded"))
fform := json.decode(fetch.post_form(url + "/form", {nombre: "Luis"}).body)
assert(fform.cuerpo == "nombre=Luis")

auth := http.get("http://usuario:clave@127.0.0.1:@PORT@/auth")
header := json.decode(auth.body).auth
assert(header == "Basic " + crypto.base64_encode("usuario:clave"))
assert(not contains(show(auth), "usuario:clave"))

r307 := fetch.post(url + "/redirect307", "cuerpo")
assert(r307.ok and r307.body == "cuerpo" and r307.url == url + "/echo")
r303 := fetch.post(url + "/redirect303", "x")
assert(json.decode(r303.body).method == "GET")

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

fmp := fetch.post_multipart(url + "/upload", {nombre: "Eva"}, {
    archivo: {filename: "nota.txt", content_type: "text/plain", data: "hola"}
})
assert(fmp.ok)
fparsed := json.decode(fmp.body)
assert(fparsed.nombre == "Eva" and fparsed.content_type == "text/plain" and fparsed.size == 4)

static := http.get_bytes("http://127.0.0.1:@STATIC_PORT@/x.bin")
assert(static.ok)
assert(static.body == bytes([0, 1, 255, 16]))
assert(static.headers["content-type"] == "application/octet-stream")

# Descarga y subida grandes en streaming, sin cargar el cuerpo en la VM.
ruta_big := path.join(fs.temp_dir(), "senion-big-" + rand.token(8) + ".bin")
dl_big := http.download(big + "/big", ruta_big, {timeout: 60})
assert(dl_big.ok and dl_big.size == 3000000)
raw := fs.read_bytes(ruta_big)
assert(len(raw) == 3000000 and raw[0] == 0 and raw[2999999] == 255)
fs.remove(ruta_big)

up_big := http.post_multipart(big + "/upload", {}, {
    archivo: {filename: "grande.bin", content_type: "application/octet-stream", path: "@BIGFILE@"}
}, {timeout: 60})
assert(up_big.ok)
big_parsed := json.decode(up_big.body)
assert(big_parsed.size == 3000000)
assert(big_parsed.filename == "grande.bin")
assert(big_parsed.sha256 == "@BIG_HASH@")

# Respuesta chunked con trailer, tanto en buffer como en descarga.
chunk := "http://127.0.0.1:@CHUNK_PORT@/chunked"
chunked := http.get_bytes(chunk)
assert(chunked.ok and chunked.body == bytes("hola mundo"))
assert(fetch.get(chunk).body == "hola mundo")
ruta_chunk := path.join(fs.temp_dir(), "senion-chunk-" + rand.token(8) + ".bin")
dl_chunk := http.download(chunk, ruta_chunk)
assert(dl_chunk.ok and dl_chunk.size == 10)
assert(fs.read_text(ruta_chunk) == "hola mundo")
fs.remove(ruta_chunk)

# HTTPS real contra el servidor local con CA propia.
secure := "https://127.0.0.1:@TLS_PORT@/secure"
trusted := fetch.get(secure, {tls: {ca_cert: "@CA@"}})
assert(trusted.ok and json.decode(trusted.body).seguro == true)
trusted_http := http.get_json(secure, {tls: {ca_cert: "@CA@"}})
assert(trusted_http.seguro == true)
untrusted := fetch.get(secure)
assert(untrusted.ok == false and untrusted.status == 0)

# Keep-alive: varias peticiones seguidas comparten una sola conexión TCP.
keep := "http://127.0.0.1:@KEEP_PORT@"
ka1 := http.get_json(keep + "/one")
ka2 := http.get_json(keep + "/two")
ka3 := fetch.post_json(keep + "/three", {a: 1})
ka4 := fetch.get_json(keep + "/four")
assert(ka1.conn == ka2.conn and ka2.conn == ka3.conn and ka3.conn == ka4.conn)
assert(ka1.req == 1 and ka2.req == 2 and ka3.req == 3 and ka4.req == 4)
assert(contains(ka1.connection, "keep-alive"))
ka_close := http.get_json(keep + "/close")
ka_after_close := http.get_json(keep + "/after-close")
assert(ka_after_close.conn != ka_close.conn)
assert(ka_after_close.req == 1)
ka_stale := http.get_json(keep + "/stale")
ka_after_stale := http.get_json(keep + "/after-stale")
assert(ka_after_stale.conn != ka_stale.conn)
assert(ka_after_stale.req == 1)

# Compresión gzip/deflate negociada y descomprimida en buffer y descarga.
comp := "http://127.0.0.1:@COMP_PORT@"
gz := fetch.get_json(comp + "/gzip")
assert(gz.comprimido == true and contains(gz.accept, "gzip"))
assert(http.get_json(comp + "/deflate").comprimido == true)
chunk_gz := http.get_bytes(comp + "/gzip-chunked")
assert(chunk_gz.ok and chunk_gz.body == bytes("hola comprimido"))
assert(fetch.get(comp + "/gzip-chunked").body == "hola comprimido")
ruta_gz := path.join(fs.temp_dir(), "senion-gzip-" + rand.token(8) + ".txt")
dl_gz := http.download(comp + "/gzip-chunked", ruta_gz)
assert(dl_gz.ok and dl_gz.size == 15 and fs.read_text(ruta_gz) == "hola comprimido")
fs.remove(ruta_gz)
ident := fetch.get_json(comp + "/echo", {headers: {"Accept-Encoding": "identity"}})
assert(ident.accept == "identity" and ident.comprimido == false)

# max_body configurable por petición y throw para fallos de transporte.
limited := http.get_bytes(url + "/large", {max_body: 1000})
assert(limited.ok == false and limited.status == 0)
assert(contains(limited.error, "too large"))
allowed := fetch.get_bytes(url + "/large", {max_body: 300000})
assert(allowed.ok and len(allowed.body) == 200000)
thrown := attempt(fn()
    return http.get(url + "/json", {max_body: 10, throw: true})
end)
assert(thrown.ok == false and contains(thrown.error, "too large"))
network_throw := attempt(fn()
    return fetch.get("http://127.0.0.1:1/x", {timeout: 1, throw: true})
end)
assert(network_throw.ok == false)
leaked := fetch.get("http://secreto:clave@127.0.0.1:1/x", {timeout: 1})
assert(leaked.ok == false)
assert(not contains(show(leaked), "secreto") and not contains(show(leaked), "clave"))

# mTLS: dos certificados de cliente en el mismo origen usan conexiones distintas.
mtls := "https://127.0.0.1:@MTLS_PORT@"
ca := "@CA@"
mc1 := fetch.get_json(mtls + "/who", {tls: {ca_cert: ca, client_cert: "@C1@", client_key: "@K1@"}})
mc1b := fetch.get_json(mtls + "/who", {tls: {ca_cert: ca, client_cert: "@C1@", client_key: "@K1@"}})
mc2 := fetch.get_json(mtls + "/who", {tls: {ca_cert: ca, client_cert: "@C2@", client_key: "@K2@"}})
assert(mc1.client == "client1" and mc1b.client == "client1")
assert(mc2.client == "client2")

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


class PersistentHandler(socketserver.StreamRequestHandler):
    lock = threading.Lock()
    next_connection = 0
    connections = 0
    requests = 0

    def handle(self):
        with PersistentHandler.lock:
            PersistentHandler.next_connection += 1
            conn = PersistentHandler.next_connection
            PersistentHandler.connections += 1
        req_on_conn = 0
        while True:
            line = self.rfile.readline()
            if not line:
                break
            if line in (b"\r\n", b"\n"):
                continue
            request_line = line.decode("latin1").strip()
            parts = request_line.split(" ")
            path = parts[1] if len(parts) > 1 else "/"
            headers = {}
            while True:
                header = self.rfile.readline()
                if header in (b"\r\n", b"\n", b""):
                    break
                key, _, value = header.decode("latin1").partition(":")
                headers[key.strip().lower()] = value.strip()
            length = int(headers.get("content-length", "0") or "0")
            if length:
                self.rfile.read(length)
            req_on_conn += 1
            with PersistentHandler.lock:
                PersistentHandler.requests += 1
                total = PersistentHandler.requests
            payload = json.dumps(
                {
                    "conn": conn,
                    "req": req_on_conn,
                    "total": total,
                    "connection": headers.get("connection", ""),
                }
            ).encode()
            if path == "/close":
                connection = b"close"
            else:
                connection = b"keep-alive"
            response = (
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                b"Content-Length: " + str(len(payload)).encode() + b"\r\n"
                b"Connection: " + connection + b"\r\n\r\n" + payload
            )
            self.wfile.write(response)
            self.wfile.flush()
            if path in ("/close", "/stale"):
                break


class CompressedHandler(socketserver.BaseRequestHandler):
    def handle(self):
        data = b""
        self.request.settimeout(5)
        while b"\r\n\r\n" not in data:
            chunk = self.request.recv(4096)
            if not chunk:
                return
            data += chunk
        head = data.split(b"\r\n\r\n", 1)[0].decode("latin1")
        lines = head.split("\r\n")
        path = lines[0].split(" ")[1]
        headers = {}
        for line in lines[1:]:
            key, _, value = line.partition(":")
            headers[key.strip().lower()] = value.strip()
        accept = headers.get("accept-encoding", "")
        if path == "/gzip":
            payload = gzip.compress(json.dumps({"comprimido": True, "accept": accept}).encode())
            self.request.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                b"Content-Encoding: gzip\r\nContent-Length: "
                + str(len(payload)).encode()
                + b"\r\nConnection: close\r\n\r\n"
                + payload
            )
        elif path == "/deflate":
            payload = zlib.compress(json.dumps({"comprimido": True, "accept": accept}).encode())
            self.request.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                b"Content-Encoding: deflate\r\nContent-Length: "
                + str(len(payload)).encode()
                + b"\r\nConnection: close\r\n\r\n"
                + payload
            )
        elif path == "/gzip-chunked":
            payload = gzip.compress("hola comprimido".encode())
            response = bytearray(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n"
                b"Content-Encoding: gzip\r\nTransfer-Encoding: chunked\r\n"
                b"Connection: close\r\n\r\n"
            )
            for index in range(0, len(payload), 7):
                part = payload[index : index + 7]
                response += f"{len(part):x}\r\n".encode() + part + b"\r\n"
            response += b"0\r\n\r\n"
            self.request.sendall(bytes(response))
        else:
            if "identity" in accept:
                payload = json.dumps({"comprimido": False, "accept": accept}).encode()
                extra = b""
            else:
                payload = gzip.compress(
                    json.dumps({"comprimido": True, "accept": accept}).encode()
                )
                extra = b"Content-Encoding: gzip\r\n"
            self.request.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                + extra
                + b"Content-Length: "
                + str(len(payload)).encode()
                + b"\r\nConnection: close\r\n\r\n"
                + payload
            )


class MtlsHandler(socketserver.StreamRequestHandler):
    def handle(self):
        self.server.connections += 1
        cert = self.request.getpeercert() or {}
        client = ""
        for rdn in cert.get("subject", ()):
            for key, value in rdn:
                if key == "commonName":
                    client = value
        while True:
            line = self.rfile.readline()
            if not line:
                break
            if line in (b"\r\n", b"\n"):
                continue
            headers = {}
            while True:
                header = self.rfile.readline()
                if header in (b"\r\n", b"\n", b""):
                    break
                key, _, value = header.decode("latin1").partition(":")
                headers[key.strip().lower()] = value.strip()
            length = int(headers.get("content-length", "0") or "0")
            if length:
                self.rfile.read(length)
            payload = json.dumps({"client": client}).encode()
            close = headers.get("connection", "").lower() == "close"
            connection = b"close" if close else b"keep-alive"
            self.wfile.write(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                b"Content-Length: " + str(len(payload)).encode() + b"\r\n"
                b"Connection: " + connection + b"\r\n\r\n" + payload
            )
            self.wfile.flush()
            if close:
                break


class MtlsServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, address, handler, context):
        super().__init__(address, handler)
        self.context = context
        self.connections = 0

    def get_request(self):
        sock, address = super().get_request()
        return self.context.wrap_socket(sock, server_side=True), address


class PersistentServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


class CompressedServer(socketserver.ThreadingTCPServer):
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


class ChunkedHandler(socketserver.BaseRequestHandler):
    def handle(self):
        data = b""
        self.request.settimeout(5)
        while b"\r\n\r\n" not in data:
            chunk = self.request.recv(4096)
            if not chunk:
                return
            data += chunk
        body = (
            b"HTTP/1.1 200 OK\r\n"
            b"Content-Type: text/plain\r\n"
            b"Transfer-Encoding: chunked\r\n"
            b"Connection: close\r\n\r\n"
            b"5;ext=1\r\nhola \r\n"
            b"5\r\nmundo\r\n"
            b"0\r\nX-Trailer: yes\r\n\r\n"
        )
        self.request.sendall(body)


class ChunkedServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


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
    big_port = free_port()
    chunk_port = free_port()
    keep_port = free_port()
    comp_port = free_port()
    mtls_port = free_port()
    chunk_server = ChunkedServer(("127.0.0.1", chunk_port), ChunkedHandler)
    chunk_thread = threading.Thread(target=chunk_server.serve_forever, daemon=True)
    chunk_thread.start()
    comp_server = CompressedServer(("127.0.0.1", comp_port), CompressedHandler)
    comp_thread = threading.Thread(target=comp_server.serve_forever, daemon=True)
    comp_thread.start()
    PersistentHandler.next_connection = 0
    PersistentHandler.connections = 0
    PersistentHandler.requests = 0
    keep_server = PersistentServer(("127.0.0.1", keep_port), PersistentHandler)
    keep_thread = threading.Thread(target=keep_server.serve_forever, daemon=True)
    keep_thread.start()
    with tempfile.TemporaryDirectory(prefix="senion-http-") as temp:
        root = pathlib.Path(temp)
        (root / "x.bin").write_bytes(bytes([0, 1, 255, 16]))
        big_file = root / "grande.bin"
        pattern = bytes(range(256)) * 4096  # 1 MiB repeated 3 times below
        big_bytes = pattern * 3
        big_file.write_bytes(big_bytes[:3000000])
        big_hash = hashlib.sha256(big_bytes[:3000000]).hexdigest()
        outside = root.parent / "senion-outside.txt"
        outside.write_text("secret")
        has_symlink = False
        try:
            (root / "link.txt").symlink_to(outside)
            has_symlink = True
        except OSError:
            pass
        (root / "server.sen").write_text(SERVER.replace("@PORT@", str(port)))
        (root / "big.sen").write_text(BIG_SERVER.replace("@PORT@", str(big_port)))
        (root / "static.sen").write_text(
            f'web.serve_static({static_port}, "{root}", '
            '{host: "127.0.0.1", log: false})\n'
        )
        (root / "client.sen").write_text(
            CLIENT.replace("@PORT@", str(port))
            .replace("@STATIC_PORT@", str(static_port))
            .replace("@BIG_PORT@", str(big_port))
            .replace("@CHUNK_PORT@", str(chunk_port))
            .replace("@KEEP_PORT@", str(keep_port))
            .replace("@COMP_PORT@", str(comp_port))
            .replace("@MTLS_PORT@", str(mtls_port))
            .replace("@TLS_PORT@", str(tls_port))
            .replace("@CA@", str(root / "ca.pem"))
            .replace("@C1@", str(root / "client1.pem"))
            .replace("@K1@", str(root / "client1.key"))
            .replace("@C2@", str(root / "client2.pem"))
            .replace("@K2@", str(root / "client2.key"))
            .replace("@BIGFILE@", str(big_file))
            .replace("@BIG_HASH@", big_hash)
        )
        subprocess.run(
            [
                "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                "-keyout", str(root / "ca.key"), "-out", str(root / "ca.pem"),
                "-days", "1", "-subj", "/CN=SenionTestCA",
                "-addext", "basicConstraints=critical,CA:TRUE",
            ],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "openssl", "req", "-newkey", "rsa:2048", "-nodes",
                "-keyout", str(root / "key.pem"), "-out", str(root / "server.csr"),
                "-subj", "/CN=localhost",
            ],
            check=True,
            capture_output=True,
        )
        (root / "ext.cnf").write_text(
            "subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\n"
        )
        subprocess.run(
            [
                "openssl", "x509", "-req", "-in", str(root / "server.csr"),
                "-CA", str(root / "ca.pem"), "-CAkey", str(root / "ca.key"),
                "-CAcreateserial", "-out", str(root / "cert.pem"), "-days", "1",
                "-extfile", str(root / "ext.cnf"),
            ],
            check=True,
            capture_output=True,
        )
        for number in (1, 2):
            subprocess.run(
                [
                    "openssl", "req", "-newkey", "rsa:2048", "-nodes",
                    "-keyout", str(root / f"client{number}.key"),
                    "-out", str(root / f"client{number}.csr"),
                    "-subj", f"/CN=client{number}",
                ],
                check=True,
                capture_output=True,
            )
            subprocess.run(
                [
                    "openssl", "x509", "-req", "-in", str(root / f"client{number}.csr"),
                    "-CA", str(root / "ca.pem"), "-CAkey", str(root / "ca.key"),
                    "-CAserial", str(root / "ca.srl"),
                    "-out", str(root / f"client{number}.pem"), "-days", "1",
                ],
                check=True,
                capture_output=True,
            )
        mtls_context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        mtls_context.load_cert_chain(str(root / "cert.pem"), str(root / "key.pem"))
        mtls_context.verify_mode = ssl.CERT_REQUIRED
        mtls_context.load_verify_locations(cafile=str(root / "ca.pem"))
        mtls_server = MtlsServer(("127.0.0.1", mtls_port), MtlsHandler, mtls_context)
        mtls_thread = threading.Thread(target=mtls_server.serve_forever, daemon=True)
        mtls_thread.start()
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
        big_server = subprocess.Popen(
            [sen, str(root / "big.sen")],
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
            wait_ready(big_server, big_port)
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
                timeout=120,
                env={**os.environ, "PATH": ""},
            )
            if result.returncode:
                sys.stdout.write(result.stdout)
                sys.stderr.write(result.stderr)
                raise SystemExit(result.returncode)
            if PersistentHandler.connections != 3 or PersistentHandler.requests != 8:
                raise SystemExit(
                    "keep-alive: se esperaban 3 conexiones y 8 peticiones, "
                    f"hubo {PersistentHandler.connections} y {PersistentHandler.requests}"
                )
            if mtls_server.connections != 2:
                raise SystemExit(
                    "mTLS: se esperaban 2 conexiones (una por certificado), "
                    f"hubo {mtls_server.connections}"
                )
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
            stop(big_server)
            stop(static)
            stop(composed)
            stop(tls_server)
            chunk_server.shutdown()
            keep_server.shutdown()
            comp_server.shutdown()
            mtls_server.shutdown()
    print("HTTP nativo (sin curl), métodos, multipart, streaming, chunked, gzip/deflate, CA, TLS, mTLS y keep-alive: ok")


if __name__ == "__main__":
    main()
