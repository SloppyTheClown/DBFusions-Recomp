"""Uses a program of ours as a player does: starts it, reads its window, clicks what is written there. It lies on the test screen behind all other
windows, never gets the focus, and the real mouse and keyboard are not touched: it gets window messages."""
import ctypes
import json
import os
import struct
import subprocess
import threading
import time
from ctypes import wintypes
from pathlib import Path

import watch

user, gdi = watch.user, ctypes.WinDLL('gdi32')
user.PrintWindow.restype = wintypes.BOOL
for name in ('CreateCompatibleDC', 'CreateDIBSection', 'SelectObject'):
    getattr(gdi, name).restype = wintypes.HANDLE
gdi.SelectObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
gdi.DeleteObject.argtypes = gdi.DeleteDC.argtypes = [wintypes.HANDLE]
gdi.CreateCompatibleDC.argtypes = [wintypes.HANDLE]
gdi.CreateDIBSection.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.UINT, ctypes.POINTER(ctypes.c_void_p), wintypes.HANDLE, wintypes.DWORD]
user.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, *[ctypes.c_int] * 4, wintypes.UINT]
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
user.MapVirtualKeyW.argtypes = [wintypes.UINT, wintypes.UINT]
kernel = watch.kernel
kernel.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
READER = Path(__file__).with_name('read_text.ps1')
NO_WINDOW = 0x08000000


class Reader:
    """Windows' text recognition, one for the whole run."""
    process, lock = None, threading.Lock()

    @classmethod
    def lines(cls, picture):
        with cls.lock:
            if cls.process is None or cls.process.poll() is not None:
                cls.process = subprocess.Popen(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', str(READER)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                               stderr=subprocess.STDOUT, text=True, encoding='utf-8', creationflags=NO_WINDOW)
                said = cls.process.stdout.readline().strip()
                assert said == 'ready', f'text recognition: {said}'
            cls.process.stdin.write(f'{picture}\n')
            cls.process.stdin.flush()
            answer = cls.process.stdout.readline()
            assert answer.startswith('['), f'text recognition: {answer}{cls.process.stdout.read()}'
            return json.loads(answer)

    @classmethod
    def end(cls):
        if cls.process:
            cls.process.stdin.close()
            cls.process.wait(10)
            cls.process.stdout.close()
            cls.process = None


class ProcessEntry(ctypes.Structure):       # PROCESSENTRY32W
    _fields_ = [('size', wintypes.DWORD), ('usage', wintypes.DWORD), ('process', wintypes.DWORD), ('heap', ctypes.c_size_t), ('module', wintypes.DWORD),
                ('threads', wintypes.DWORD), ('parent', wintypes.DWORD), ('priority', wintypes.LONG), ('flags', wintypes.DWORD), ('name', wintypes.WCHAR * 260)]


def running_in(folder):
    """The processes whose program lies in a folder: also one that a program started in its place, as an update does."""
    snapshot, entry, found = kernel.CreateToolhelp32Snapshot(2, 0), ProcessEntry(), []
    entry.size, start = ctypes.sizeof(entry), str(Path(folder).resolve()).lower() + '\\'
    going = kernel.Process32FirstW(wintypes.HANDLE(snapshot), ctypes.byref(entry))
    while going:
        if watch.program_of(entry.process).lower().startswith(start):
            found.append(entry.process)
        going = kernel.Process32NextW(wintypes.HANDLE(snapshot), ctypes.byref(entry))
    kernel.CloseHandle(snapshot)
    return found


CAMERA_OFF = 'camera = "Nothing"\nmicrophone = "Nothing"\n'


def eyes_shut(folder):
    """No test may turn on the real camera or microphone: a game's page with a QR code reader did on 2026-12-31. So nothing starts without this in its settings."""
    documents = folder / 'documents'
    assert documents.is_dir(), f'{folder} has no documents folder: the program would use the settings and saves of the user'
    file = documents / 'settings.toml'
    text = file.read_text(encoding='utf-8') if file.is_file() else ''
    if 'camera = "Nothing"' not in text or 'microphone = "Nothing"' not in text:
        text = '\n'.join(line for line in text.splitlines() if line.split(' =')[0] not in ('camera', 'microphone'))
        file.write_text(f'{CAMERA_OFF}{text}\n', encoding='utf-8')


class Program:
    def __init__(self, program, environment, *arguments, title='Dragon Ball Fusions', keep_log=False):
        assert watch.test_screen(), 'there is no screen for tests: the window would lie in the way of the user'
        eyes_shut(Path(program).resolve().parent)
        self.folder, self.title, self.log = Path(program).resolve().parent, title, Path(program).resolve().parent.parent / 'said.txt'
        with open(self.log, 'ab' if keep_log else 'wb') as said:
            self.first = subprocess.Popen([str(program), *map(str, arguments)], cwd=self.folder, env=environment, stdin=subprocess.DEVNULL, stdout=said, stderr=said, creationflags=NO_WINDOW)
        self.ended, self.windows = threading.Event(), {}
        self.keeper = threading.Thread(target=self.keep_behind, daemon=True)
        self.keeper.start()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.end()

    def keep_behind(self):
        """Puts each window under all others as soon as it appears, and again now and then; neither moved, sized nor activated."""
        turn = 0
        while not self.ended.is_set():
            if turn % 10 == 0:      # looking through all processes takes longer than through the windows
                processes = set(running_in(self.folder))
            for window in self.all_windows(processes):
                if window not in self.windows or turn % 25 == 0:
                    # WS_EX_NOACTIVATE: else Windows gives the focus to this window when the user closes theirs (2026-12-31)
                    user.SetWindowLongW(window, -20, user.GetWindowLongW(window, -20) | 0x08000000)
                    user.SetWindowPos(window, 1, 0, 0, 0, 0, 0x13)      # HWND_BOTTOM; SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
                    self.windows[window] = True
            turn += 1
            self.ended.wait(.03)

    @staticmethod
    def all_windows(processes):
        found = []

        def each(window, _):
            process = wintypes.DWORD()
            user.GetWindowThreadProcessId(window, ctypes.byref(process))
            if process.value in processes and user.IsWindowVisible(window):
                found.append(window)
            return True
        user.EnumWindows(watch.EachWindow(each), 0)
        return found

    def running(self):
        return running_in(self.folder)

    def window(self):
        return next((window for window in self.all_windows(set(self.running())) if watch.title(window).startswith(self.title)), None)

    def answers(self):
        """Windows calls a window hung when it took no message for 5 seconds."""
        window = self.window()
        return bool(window) and not user.IsHungAppWindow(window)

    def said(self):
        return self.log.read_text(encoding='utf-8', errors='replace')

    def picture(self, path=None):
        """The window as it is, also while it is covered. Gives (path, place of the inside in the picture)."""
        window = self.window()
        if not window:
            return None, None
        edges, corner = wintypes.RECT(), wintypes.POINT()
        user.GetWindowRect(window, ctypes.byref(edges))
        user.ClientToScreen(window, ctypes.byref(corner))
        width, height = edges.right - edges.left, edges.bottom - edges.top
        if width <= 0 or height <= 0:
            return None, None
        head = struct.pack('<IiiHHIIiiII', 40, width, -height, 1, 32, 0, width * height * 4, 0, 0, 0, 0)
        bits, context = ctypes.c_void_p(), gdi.CreateCompatibleDC(None)
        bitmap = gdi.CreateDIBSection(context, head, 0, ctypes.byref(bits), None, 0)
        old = gdi.SelectObject(context, bitmap)
        user.PrintWindow(window, context, 2)        # PW_RENDERFULLCONTENT, with what the graphics card draws
        data = ctypes.string_at(bits, width * height * 4)
        gdi.SelectObject(context, old)
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(context)
        path = Path(path or self.folder.parent / 'window.bmp')
        path.write_bytes(b'BM' + struct.pack('<IHHI', 54 + len(data), 0, 0, 54) + head + data)
        return path, (corner.x - edges.left, corner.y - edges.top)

    def lines(self):
        path, inside = self.picture()
        return (Reader.lines(path.resolve()), inside) if path else ([], None)

    def text(self):
        return '\n'.join(' '.join(word[0] for word in line) for line in self.lines()[0])

    def find(self, words):
        """Where words stand that are in one line: the middle of them, inside the window."""
        lines, inside = self.lines()
        wanted = words.lower().split()
        for line in lines:
            plain = [word[0].lower().strip('.,:;!?…"\'') for word in line]
            for at in range(len(plain) - len(wanted) + 1):
                if plain[at:at + len(wanted)] == wanted:
                    first, last = line[at], line[at + len(wanted) - 1]
                    return (first[1] + last[1] + last[3]) // 2 - inside[0], first[2] + first[4] // 2 - inside[1]
        return None

    def see(self, *words, seconds=30):
        """Waits until one of the words stands in the window. Gives which."""
        end = time.monotonic() + seconds
        while True:
            text = self.text()
            for one in words:
                if one.lower() in text.lower():
                    return one
            assert time.monotonic() < end, f'none of {words} is in the window after {seconds} s, it says:\n{text}\nlog:\n{self.said()[-1200:]}'
            assert self.running(), f'the program ended by itself:\n{self.said()[-1500:]}'
            time.sleep(.3)

    def click(self, words, seconds=30, wait=.25):
        end = time.monotonic() + seconds
        while not (place := self.find(words)):
            assert time.monotonic() < end, f'"{words}" to click is not in the window, it says:\n{self.text()}'
            time.sleep(.3)
        self.click_at(*place, wait)

    def click_soon(self, words):
        """As click, without the wait after it: for what has to be watched from its first moment."""
        self.click(words, wait=0)

    def click_at(self, x, y, wait=.25):
        # all without a gap: the real mouse is elsewhere, so Windows says "the mouse has left" after a move, and before the button is up that loses the click
        window, at = self.window(), y << 16 | x & 0xffff
        for message, buttons in ((0x200, 0), (0x201, 1), (0x202, 0)):       # WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP
            user.PostMessageW(window, message, buttons, at)
        time.sleep(wait)

    def key(self, code, seconds=.1):
        """Presses a key: a virtual key code."""
        window, scan = self.window(), user.MapVirtualKeyW(code, 0) << 16 | (1 << 24 if 0x25 <= code <= 0x28 else 0)      # without the mark for them the arrows are the number block's
        user.PostMessageW(window, 0x100, code, 1 | scan)
        time.sleep(seconds)
        user.PostMessageW(window, 0x101, code, 0xC0000001 | scan)

    def ready_to_kill(self):
        """Gives a function that ends it within microseconds; looking for its process first would take too long."""
        process = kernel.OpenProcess(1, False, self.first.pid)
        return lambda: kernel.TerminateProcess(wintypes.HANDLE(process), 1)

    def kill(self):
        """Ends it at once, as the Task Manager does."""
        for process in self.running():
            handle = kernel.OpenProcess(1 | 0x100000, False, process)       # PROCESS_TERMINATE | SYNCHRONIZE
            if handle:
                kernel.TerminateProcess(wintypes.HANDLE(handle), 1)
                kernel.WaitForSingleObject(wintypes.HANDLE(handle), 10000)
                kernel.CloseHandle(handle)

    def end(self):
        self.kill()
        self.ended.set()
        self.keeper.join(5)
        assert not self.log.is_file() or 'the camera is on' not in self.said(), 'the program turned on the real camera'


def environment(folder, **more):
    """For a program of ours: settings of its own, no question to GitHub. `folder` is where AppData goes."""
    screen = watch.test_screen()
    more = {'FUSIONS_TEST_WINDOW': f'{screen[0] + 40},{screen[1] + 40}', **more} if screen else more
    return dict(os.environ, APPDATA=str(Path(folder) / 'appdata'), **{'FUSIONS_UPDATE_URL': 'http://127.0.0.1:9/', **more})      # port 9: nobody answers there
