"""Stands between one copy of the game and the relay and changes what that copy sends or gets: for the others this is a player with a changed game.
Works with every release, because nothing in the program is changed. Only on 127.0.0.1.

What it changes is chosen with `attack` (ATTACKS below); without one it only writes down what goes by in `seen` ("to relay" / "to player", message).
The messages are those of relay/src/wire.rs and Zakuro's services/uds.rs, written with postcard: numbers in pieces of 7 bits, lists and texts with their length first."""
import random
import socket
import struct
import threading

# relay/src/wire.rs: the places in ToRoom and FromRoom
TO_PACKET, TO_CONTENT = 2, 3
FROM_PACKET, FROM_CONTENT = 3, 4
# services/uds.rs: the places in Wireless
BEACON, JOIN, WELCOME, PEERS, DATA = 0, 1, 2, 4, 6
NETWORK_SIZE = 0x108        # what a Welcome's network has to have


def number(value):
    out = b''
    while value > 127:
        out += bytes([value & 127 | 128])
        value >>= 7
    return out + bytes([value])


def read_number(data, at):
    value = shift = 0
    while True:
        value |= (data[at] & 127) << shift
        shift += 7
        at += 1
        if not data[at - 1] & 128:
            return value, at


def blob(data):
    return number(len(data)) + data


def read_blob(data, at):
    size, at = read_number(data, at)
    assert at + size <= len(data)
    return data[at:at + size], at + size


def frame(kind, body, masked):
    size, mark = len(body), 128 if masked else 0
    if size < 126:
        head = bytes([128 | kind, mark | size])
    elif size < 65536:
        head = bytes([128 | kind, mark | 126]) + struct.pack('>H', size)
    else:
        head = bytes([128 | kind, mark | 127]) + struct.pack('>Q', size)
    return head + (bytes(4) if masked else b'') + body       # a mask of zeros leaves the body as it is


class Stream:
    def __init__(self, end):
        self.end, self.waiting = end, b''

    def exactly(self, count):
        while len(self.waiting) < count:
            part = self.end.recv(65536)
            if not part:
                raise ConnectionError
            self.waiting += part
        data, self.waiting = self.waiting[:count], self.waiting[count:]
        return data

    def head(self):
        while b'\r\n\r\n' not in self.waiting:
            part = self.end.recv(65536)
            if not part:
                raise ConnectionError
            self.waiting += part
        head, _, self.waiting = self.waiting.partition(b'\r\n\r\n')
        return head + b'\r\n\r\n'

    def frame(self):
        """(last, kind, body) of one, without its mask."""
        first, second = self.exactly(2)
        size = second & 127
        if size == 126:
            size = struct.unpack('>H', self.exactly(2))[0]
        elif size == 127:
            size = struct.unpack('>Q', self.exactly(8))[0]
        mask = self.exactly(4) if second & 128 else bytes(4)
        body = self.exactly(size)
        if any(mask):
            whole = (mask * (size // 4 + 1))[:size]
            body = (int.from_bytes(body, 'big') ^ int.from_bytes(whole, 'big')).to_bytes(size, 'big')
        return bool(first & 128), first & 15, body


class BadPlayer:
    def __init__(self, relay_port):
        self.relay_port, self.attack, self.done, self.seen = relay_port, None, 0, []
        self.chance, self.data_seen = random.Random(1), 0
        self.server = socket.create_server(('127.0.0.1', 0))
        self.port = self.server.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def end(self):
        self.server.close()

    def serve(self):
        while True:
            try:
                player, _ = self.server.accept()
                relay = socket.create_connection(('127.0.0.1', self.relay_port), 5)
            except OSError:
                return
            relay.settimeout(None)
            for end in (player, relay):
                end.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            threading.Thread(target=self.carry, args=(player, relay, True), daemon=True).start()
            threading.Thread(target=self.carry, args=(relay, player, False), daemon=True).start()

    def carry(self, source, target, from_player):
        stream, parts = Stream(source), b''
        try:
            target.sendall(stream.head())
            while True:
                last, kind, body = stream.frame()
                if kind >= 8:
                    target.sendall(frame(kind, body, from_player))
                    continue
                parts += body
                if not last:
                    continue
                message, parts = parts, b''
                self.seen.append(('to relay' if from_player else 'to player', message))
                for one in self.changed(message) if from_player else [message]:
                    target.sendall(frame(2, one, from_player))
        except (OSError, ConnectionError):
            pass
        for end in (source, target):
            try:
                end.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def changed(self, message):
        """The messages that go out in place of this one."""
        if not self.attack:
            return [message]
        got = ATTACKS[self.attack](self, message)
        if got is None:
            return [message]
        self.done += 1
        return got


def packet(message):
    """(to whom, body) of a ToRoom::Packet, else None."""
    if message[:1] != bytes([TO_PACKET]) or len(message) < 8:
        return None
    return message[1:7], read_blob(message, 7)[0]


def as_packet(to, body):
    return bytes([TO_PACKET]) + to + blob(body)


def long_mod_list(self, message):
    if message[0] != TO_CONTENT:
        return None
    # 5000 moves that nobody has: (a move, number, 0, (number, 0), hash). The text made of it for the game would have 40000 letters
    entries = b''.join(bytes([2]) + number(row) + b'\0' + number(row) + b'\0' + number(1) for row in range(5000))
    return [bytes([TO_CONTENT]) + blob(number(5000) + entries)]


def wrong_network_size(self, message):
    if not (got := packet(message)) or got[1][:1] != bytes([WELCOME]):
        return None
    to, body = got
    node, at = read_number(body, 1)
    network, at = read_blob(body, at)
    assert len(network) == NETWORK_SIZE, f'a network has {len(network)} bytes now, this test knows {NETWORK_SIZE}'
    return [as_packet(to, bytes([WELCOME]) + number(node) + blob(network[:68]) + body[at:])]


def payload_place(body):
    """Where the payload's length stands in a Wireless::Data: behind network_id, channel (one byte), from and to."""
    _, at = read_number(body, 1)
    _, at = read_number(body, at + 1)
    return read_number(body, at)[1]


def every(self, count, message):
    """(to whom, body) of each count-th piece of the game's own data."""
    got = packet(message)
    if not got or got[1][:1] != bytes([DATA]):
        return None
    self.data_seen += 1
    return None if self.data_seen % count else got


def too_long_a_length(self, message):
    """A piece of the game's data that says it has four gigabytes and one that stops in the middle, then the right one."""
    if not (got := every(self, 10, message)):
        return None
    to, body = got
    at = payload_place(body)
    payload, _ = read_blob(body, at)
    return [as_packet(to, body[:at] + number(0xffffffff) + payload), as_packet(to, body[:at] + number(len(payload)) + payload[:len(payload) // 2]), message]


def random_bytes(self, message):
    """The game's own data with other bytes in it, of the right length: the emulator takes this and the game has to read it."""
    if not (got := every(self, 20, message)):
        return None
    to, body = got
    at = payload_place(body)
    payload, end = read_blob(body, at)
    if len(payload) < 16:
        return None
    payload = bytearray(payload)
    for _ in range(8):
        payload[self.chance.randrange(len(payload))] = self.chance.randrange(256)
    return [as_packet(to, body[:at] + blob(bytes(payload)) + body[end:])]


ATTACKS = {
    'a mod list that is far too long': long_mod_list,
    'a network block of the wrong size': wrong_network_size,
    'a length that is larger than the message': too_long_a_length,
    'random bytes in the middle of a battle': random_bytes,
}
