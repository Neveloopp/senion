#!/usr/bin/env python3
"""Local end-to-end smoke test for the native WebSocket client.

Implements a minimal RFC 6455 echo server with the standard library, then runs
a Senion script that connects, sends text and binary, pings and closes.
"""

import base64
import hashlib
import pathlib
import socket
import struct
import subprocess
import sys
import tempfile
import threading

GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

CLIENT = r'''
id := ws.connect("ws://127.0.0.1:@PORT@/")
assert(ws.is_open(id))

ws.send(id, "hola")
m := ws.recv(id)
assert(m.type == "text")
assert(m.text == "hola")

ws.send_bytes(id, bytes([0, 1, 255]))
b := ws.recv(id)
assert(b.type == "binary")
assert(b.bytes == bytes([0, 1, 255]))

ws.ping(id, "pa")
p := ws.recv(id)
assert(p.type == "pong")
assert(bin.to_text(p.bytes) == "pa")

ws.close(id, 1000)
c := ws.recv(id)
when c != nil then
    assert(c.type == "close")
end
assert(ws.is_open(id) == false)
'''


def recv_exact(conn, size):
    buffer = b""
    while len(buffer) < size:
        chunk = conn.recv(size - len(buffer))
        if not chunk:
            raise ConnectionError("connection closed")
        buffer += chunk
    return buffer


def read_frame(conn):
    first, second = recv_exact(conn, 2)
    opcode = first & 0x0F
    masked = second >> 7
    length = second & 0x7F
    if length == 126:
        (length,) = struct.unpack("!H", recv_exact(conn, 2))
    elif length == 127:
        (length,) = struct.unpack("!Q", recv_exact(conn, 8))
    mask = recv_exact(conn, 4) if masked else b""
    payload = recv_exact(conn, length) if length else b""
    if mask:
        payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
    return opcode, payload


def send_frame(conn, opcode, payload):
    header = bytes([0x80 | opcode])
    length = len(payload)
    if length < 126:
        header += bytes([length])
    elif length < 65536:
        header += bytes([126]) + struct.pack("!H", length)
    else:
        header += bytes([127]) + struct.pack("!Q", length)
    conn.sendall(header + payload)


def serve(listener):
    listener.settimeout(15)
    conn, _ = listener.accept()
    conn.settimeout(15)
    data = b""
    while b"\r\n\r\n" not in data:
        data += conn.recv(4096)
    headers = {}
    for line in data.split(b"\r\n")[1:]:
        if b":" in line:
            name, value = line.split(b":", 1)
            headers[name.strip().lower()] = value.strip()
    key = headers[b"sec-websocket-key"]
    accept = base64.b64encode(hashlib.sha1(key + GUID).digest()).decode()
    conn.sendall(
        (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
        ).encode()
    )
    while True:
        opcode, payload = read_frame(conn)
        if opcode == 0x8:
            send_frame(conn, 0x8, b"")
            break
        if opcode == 0x9:
            send_frame(conn, 0xA, payload)
            continue
        send_frame(conn, opcode, payload)
    conn.close()


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: tools/test_ws.py /path/to/sen")
    sen = str(pathlib.Path(sys.argv[1]).resolve())

    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", 0))
    listener.listen(1)
    port = listener.getsockname()[1]
    server = threading.Thread(target=serve, args=(listener,), daemon=True)
    server.start()

    with tempfile.TemporaryDirectory(prefix="senion-ws-") as temp:
        client = pathlib.Path(temp) / "client.sen"
        client.write_text(CLIENT.replace("@PORT@", str(port)))
        result = subprocess.run(
            [sen, str(client)], capture_output=True, text=True, timeout=30
        )
        if result.returncode:
            sys.stdout.write(result.stdout)
            sys.stderr.write(result.stderr)
            raise SystemExit(result.returncode)
    print("WebSocket nativo (texto, binario, ping y cierre): ok")


if __name__ == "__main__":
    main()
