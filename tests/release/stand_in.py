"""A stand-in for GitHub's list of releases, on this PC only. The program under test is sent to it by FUSIONS_UPDATE_URL."""
import hashlib
import http.server
import json
import threading
import time


class GitHub:
    """offer() says what there is to download. Changes to `release` and `behaviour` count from the next request on."""

    def __init__(self):
        self.files, self.release, self.asked, self.behaviour = {}, None, [], None
        stand_in = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                stand_in.asked.append(self.path)
                name = self.path.split('?')[0].strip('/')
                data = json.dumps([stand_in.release] if stand_in.release else []).encode() if not name else stand_in.files.get(name)
                if stand_in.behaviour == 'silent':
                    time.sleep(60)
                    return
                self.send_response(200 if data is not None else 404)
                self.send_header('Content-Length', str(len(data or b'')))
                self.end_headers()
                if name.endswith('.zip') and stand_in.behaviour == 'breaks':
                    self.wfile.write(data[:len(data) // 2])
                    self.close_connection = True
                elif name.endswith('.zip') and stand_in.behaviour == 'slow':
                    for start in range(0, len(data), 1 << 20):
                        self.wfile.write(data[start:start + (1 << 20)])
                        time.sleep(.2)
                else:
                    self.wfile.write(data or b'')

            def handle(self):
                try:
                    super().handle()
                except ConnectionError:     # the program was ended while it was downloading
                    pass

            def log_message(self, *_):
                pass
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.server.daemon_threads = True
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.address = f'http://127.0.0.1:{self.server.server_port}/'

    def offer(self, version, data, digest='right', signature=None):
        """A release with our zip. digest: 'right', None or another one. signature: the text of the .sig file beside it."""
        name = f'DragonBallFusions-{version}-windows-x64.zip'
        self.files = {name: data}
        asset = {'name': name, 'browser_download_url': self.address + name}
        if digest:
            asset['digest'] = 'sha256:' + (hashlib.sha256(data).hexdigest() if digest == 'right' else digest)
        assets = [asset]
        if signature is not None:
            self.files[name + '.sig'] = signature.encode()
            assets.append({'name': name + '.sig', 'browser_download_url': f'{self.address}{name}.sig'})
        self.release = {'tag_name': f'v{version}', 'draft': False, 'prerelease': False, 'body': 'What is new', 'assets': assets}

    def close(self):
        self.server.shutdown()
        self.server.server_close()
