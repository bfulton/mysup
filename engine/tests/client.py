"""Sessions of a MariaDB server over its socket, for tests that need several
at once: each says what it was answered to the error's number, and whether it
is still waiting.

The text protocol and nothing else, as root without a password.
"""

import select
import socket
import struct
import time

CLIENT = (1 | 2 | 8 | 0x200 | 0x2000 | 0x8000 | 0x20000 | 0x80000)
# LONG_PASSWORD, FOUND_ROWS, CONNECT_WITH_DB, PROTOCOL_41, TRANSACTIONS,
# SECURE_CONNECTION, MULTI_RESULTS, PLUGIN_AUTH: FOUND_ROWS goes again below.
CLIENT &= ~2


class Error(Exception):
    """The server's answer to a statement it refused."""

    def __init__(self, code, text):
        super().__init__(f"{code} {text}")
        self.code, self.text = code, text


class Gone(Exception):
    """The connection ended."""


class Answer:
    """What a statement was answered: rows as lists of strings, or how many
    rows it changed, or an error."""

    def __init__(self, rows=None, changed=0, info="", last_id=0, error=None,
                 warnings=0):
        self.rows, self.changed, self.info = rows, changed, info
        self.last_id, self.error, self.warnings = last_id, error, warnings

    def __repr__(self):
        if self.error:
            return f"error {self.error.code}"
        if self.rows is not None:
            return " ".join("(" + ",".join(
                "NULL" if v is None else v for v in r) + ")"
                for r in self.rows) or "no rows"
        return f"ok {self.changed}"


def _length(b, at):
    """A length-encoded number at `at`: it, and where it ends."""
    first = b[at]
    if first < 0xfb:
        return first, at + 1
    if first == 0xfb:
        return None, at + 1
    n = {0xfc: 2, 0xfd: 3, 0xfe: 8}[first]
    return int.from_bytes(b[at + 1:at + 1 + n], "little"), at + 1 + n


class Session:
    def __init__(self, path, db="", name="", timeout=60):
        self.name, self.timeout = name, timeout
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(timeout)
        self.sock.connect(path)
        self.buffer = b""
        self.waits = False
        hello = self._packet()
        if hello[0] == 0xff:
            raise self._error(hello)
        end = hello.index(b"\0", 1)
        self.id = struct.unpack_from("<I", hello, end + 1)[0]
        self._send(struct.pack("<IIB23x", CLIENT, 1 << 24, 45) + b"root\0\0"
                   + db.encode() + b"\0mysql_native_password\0", 1)
        answer = self._packet()
        while answer[0] == 0xfe:
            # Another way to say who one is: the empty password is empty in
            # each of them.
            self._send(b"", self.seq + 1)
            answer = self._packet()
        if answer[0] == 0xff:
            raise self._error(answer)

    # -- packets --------------------------------------------------------

    def _send(self, body, seq):
        self.sock.sendall(len(body).to_bytes(3, "little") + bytes([seq])
                          + body)

    def _need(self, n):
        while len(self.buffer) < n:
            try:
                more = self.sock.recv(1 << 16)
            except ConnectionError as e:
                raise Gone(str(e)) from None
            if not more:
                raise Gone("the server closed the connection")
            self.buffer += more

    def _packet(self):
        whole = b""
        while True:
            self._need(4)
            n = int.from_bytes(self.buffer[:3], "little")
            self._need(4 + n)
            self.seq = self.buffer[3]
            whole += self.buffer[4:4 + n]
            self.buffer = self.buffer[4 + n:]
            if n < 0xffffff:
                return whole

    @staticmethod
    def _error(p):
        code = struct.unpack_from("<H", p, 1)[0]
        text = p[3:].decode(errors="replace")
        return Error(code, text[6:] if text.startswith("#") else text)

    # -- statements -----------------------------------------------------

    def send(self, sql):
        """Send a statement and do not wait for its answer."""
        assert not self.waits, f"{self.name} still waits for an answer"
        self.waits = True
        try:
            self._send(b"\x03" + sql.encode(), 0)
        except ConnectionError as e:
            raise Gone(str(e)) from None

    def ready(self, within=0.0):
        """Whether the answer is there, or comes within so many seconds."""
        if self.buffer:
            return True
        return bool(select.select([self.sock], [], [], within)[0])

    def answer(self):
        """The answer to what was sent: of a CALL, the first result's."""
        assert self.waits
        first, more = None, True
        while more:
            a, more = self._result()
            first = first or a
        self.waits = False
        return first

    def _result(self):
        p = self._packet()
        if p[0] == 0xff:
            return Answer(error=self._error(p)), False
        if p[0] == 0x00:
            changed, at = _length(p, 1)
            last_id, at = _length(p, at)
            status, warnings = struct.unpack_from("<HH", p, at)
            return (Answer(changed=changed, last_id=last_id,
                           info=p[at + 4:].decode(errors="replace"),
                           warnings=warnings), bool(status & 8))
        columns, _ = _length(p, 0)
        for _ in range(columns):
            self._packet()
        self._packet()  # the end of the columns
        rows = []
        while True:
            p = self._packet()
            if p[0] == 0xff:
                return Answer(error=self._error(p)), False
            if p[0] == 0xfe and len(p) < 9:
                warnings, status = struct.unpack_from("<HH", p, 1)
                return Answer(rows=rows, warnings=warnings), bool(status & 8)
            row, at = [], 0
            for _ in range(columns):
                n, at = _length(p, at)
                if n is None:
                    row.append(None)
                    continue
                row.append(p[at:at + n].decode(errors="replace"))
                at += n
            rows.append(row)

    def ask(self, sql):
        """Send a statement and wait for its answer."""
        self.send(sql)
        return self.answer()

    def sql(self, sql):
        """The rows a statement answers. An error is raised."""
        a = self.ask(sql)
        if a.error:
            raise Error(a.error.code, f"{a.error.text}, to: {sql[:200]}")
        return a.rows if a.rows is not None else []

    def close(self):
        self.sock.close()


def until(what, within=10.0, step=0.005):
    """Wait until `what()` holds. Whether it came to."""
    end = time.monotonic() + within
    while not what():
        if time.monotonic() > end:
            return False
        time.sleep(step)
    return True
