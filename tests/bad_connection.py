"""A bad internet connection on this PC: stands between a player and the relay and makes the way slow, uneven, stuck or cut.

    python bad_connection.py --to 127.0.0.1:24874 --listen 24881 [--delay 60] [--jitter 40] [--freeze 2 --every 45] [--cut 120] [--log <file>]

Start one for each player, each with its own port, and give that player relay_address = "ws://127.0.0.1:24881" in settings.toml.
    --delay   ms added to each way (there and back make twice this)
    --jitter  up to this many ms more, another number for each piece
    --freeze  seconds in which nothing gets through, about every --every seconds; then all of it comes at once, like lost packets on TCP
    --cut     after so many seconds the connection breaks without a goodbye, once; a new one is let through
    --seed    the same number makes the same uneven way again
Both relay and players talk over TCP, which never loses or swaps anything: a loss on the way is only seen as a wait, so that is what is made here.
Only the relay's own ws:// address works, wss:// (TLS) checks the server's name. Listens on 127.0.0.1 only."""
import argparse
import queue
import random
import socket
import struct
import sys
import threading
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--to', required=True)
    parser.add_argument('--listen', type=int, required=True)
    for name, usual in (('delay', 0), ('jitter', 0), ('freeze', 0), ('every', 45), ('cut', 0)):
        parser.add_argument('--' + name, type=float, default=usual)
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--log')
    wanted = parser.parse_args()
    host, _, port = wanted.to.rpartition(':')
    log = open(wanted.log, 'w', encoding='utf-8', buffering=1) if wanted.log else sys.stderr
    began, lock, chance = time.monotonic(), threading.Lock(), random.Random(wanted.seed)
    was_cut = threading.Event()
    # both ways are stuck at the same time, as when Wi-Fi drops out
    stuck, at = [], 0.0
    while wanted.freeze and at < 6 * 3600:
        at += wanted.every * chance.uniform(0.5, 1.5)
        stuck.append((at, at + wanted.freeze))
        at += wanted.freeze

    def say(text):
        with lock:
            print(f'{time.monotonic() - began:8.2f} {text}', file=log, flush=True)

    def when(now, last):
        """when a piece that came now arrives: never before the one ahead of it"""
        with lock:
            due = now + (wanted.delay + chance.uniform(0, wanted.jitter)) / 1000
        for first, end in stuck:
            if first <= due - began < end:
                due = began + end
        return max(due, last)

    def carry(name, source, target):
        pieces, counts = queue.Queue(), [0, 0, 0.0]

        def deliver():
            while (piece := pieces.get()) is not None:
                came, due, data = piece
                time.sleep(max(0, due - time.monotonic()))
                counts[2] = max(counts[2], time.monotonic() - came)
                try:
                    target.sendall(data)
                except OSError:
                    break
            # an end is passed on too, after what came before it
            for end in (source, target):
                try:
                    end.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass
            say(f'{name}: ended, {counts[0]} pieces, {counts[1]} bytes, longest on the way {counts[2] * 1000:.0f} ms')

        threading.Thread(target=deliver, daemon=True).start()
        last = 0.0
        while True:
            try:
                data = source.recv(65536)
            except OSError:
                data = b''
            if not data:
                pieces.put(None)
                return
            now = time.monotonic()
            last = when(now, last)
            counts[0] += 1
            counts[1] += len(data)
            pieces.put((now, last, data))

    def cut(ends):
        time.sleep(max(0, began + wanted.cut - time.monotonic()))
        if was_cut.is_set():
            return
        was_cut.set()
        say('CUT')
        for end in ends:
            # a reset instead of a proper end
            end.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack('hh', 1, 0))
            end.close()

    server = socket.create_server(('127.0.0.1', wanted.listen))
    say(f'ready: 127.0.0.1:{wanted.listen} to {wanted.to}, {wanted.delay:g} ms + up to {wanted.jitter:g} each way'
        + (f', {wanted.freeze:g} s stuck about every {wanted.every:g} s' if wanted.freeze else '') + (f', cut after {wanted.cut:g} s' if wanted.cut else ''))
    print('ready', flush=True)
    while True:
        player, _ = server.accept()
        try:
            relay = socket.create_connection((host, int(port)), 5)
        except OSError as error:
            say(f'the relay is not there: {error}')
            player.close()
            continue
        for end in (player, relay):
            end.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            end.settimeout(None)
        say('connected')
        threading.Thread(target=carry, args=('player to relay', player, relay), daemon=True).start()
        threading.Thread(target=carry, args=('relay to player', relay, player), daemon=True).start()
        if wanted.cut and not was_cut.is_set():
            threading.Thread(target=cut, args=((player, relay),), daemon=True).start()


if __name__ == '__main__':
    main()
