"""A minimal RCON client (vanilla's remote console protocol), standard library only."""
import socket
import struct
import time

LOGIN, COMMAND, RESPONSE = 3, 2, 0


class RconError(Exception):
    pass


class Rcon:
    def __init__(self, host, port, password, timeout=30.0):
        self.host, self.port, self.password, self.timeout = host, port, password, timeout
        self.sock = None
        self.next_id = 1

    def connect(self, wait=0.0):
        """Connects and logs in, retrying for `wait` seconds while the server starts."""
        deadline = time.monotonic() + wait
        while True:
            try:
                self.sock = socket.create_connection((self.host, self.port), timeout=self.timeout)
                break
            except OSError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(1.0)
        rid, _, _ = self._exchange(LOGIN, self.password)
        if rid == -1:
            raise RconError('RCON login refused')
        return self

    def close(self):
        if self.sock:
            self.sock.close()
            self.sock = None

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def _send(self, kind, body):
        rid = self.next_id
        self.next_id += 1
        payload = struct.pack('<ii', rid, kind) + body.encode('utf-8') + b'\x00\x00'
        self.sock.sendall(struct.pack('<i', len(payload)) + payload)
        return rid

    def _read_packet(self):
        head = self._recv(4)
        (length,) = struct.unpack('<i', head)
        data = self._recv(length)
        rid, kind = struct.unpack('<ii', data[:8])
        return rid, kind, data[8:-2].decode('utf-8', 'replace')

    def _recv(self, n):
        out = b''
        while len(out) < n:
            chunk = self.sock.recv(n - len(out))
            if not chunk:
                raise RconError('RCON connection closed')
            out += chunk
        return out

    def _exchange(self, kind, body):
        rid = self._send(kind, body)
        while True:
            got = self._read_packet()
            if got[0] in (rid, -1) and got[1] in (RESPONSE, COMMAND):
                return got

    def command(self, cmd):
        """Runs one command; returns its output. Long outputs come in several packets: a second,
        empty command marks where the first one's output ends."""
        rid = self._send(COMMAND, cmd)
        marker = self._send(COMMAND, '')
        parts = []
        while True:
            got_id, _, body = self._read_packet()
            if got_id == rid:
                parts.append(body)
            elif got_id == marker:
                # Vanilla answers an empty command with an empty-ish reply; drain nothing more.
                return ''.join(parts)
