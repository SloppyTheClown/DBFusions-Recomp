"""Watches over a test run (Windows): everything it starts is in one job, which ends with the run; windows that take the focus, lie on the wrong
screen or on top of the user's; files of the user that change."""
import ctypes
import hashlib
import os
import threading
import time
import winreg
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes
from pathlib import Path

kernel, user, dwm = ctypes.WinDLL('kernel32', use_last_error=True), ctypes.WinDLL('user32', use_last_error=True), ctypes.WinDLL('dwmapi')
kernel.CreateJobObjectW.restype = kernel.OpenProcess.restype = wintypes.HANDLE
kernel.CreateJobObjectW.argtypes = [ctypes.c_void_p, wintypes.LPCWSTR]
kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel.CloseHandle.argtypes = [wintypes.HANDLE]
kernel.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
kernel.TerminateJobObject.argtypes = kernel.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
kernel.IsProcessInJob.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.POINTER(wintypes.BOOL)]
kernel.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
kernel.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD, ctypes.c_void_p]
kernel.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
EachWindow = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
EachScreen = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.LPARAM)
OnEvent = ctypes.WINFUNCTYPE(None, wintypes.HANDLE, wintypes.DWORD, wintypes.HWND, wintypes.LONG, wintypes.LONG, wintypes.DWORD, wintypes.DWORD)
user.SetWinEventHook.restype = wintypes.HANDLE
user.SetWinEventHook.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.HMODULE, OnEvent, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD]
user.UnhookWinEvent.argtypes = [wintypes.HANDLE]
user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
dwm.DwmGetWindowAttribute.argtypes = [wintypes.HWND, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD]
QUERY_LIMITED = 0x1000
UNSEEN = 0x08080020      # WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT
GRACE = 1.0     # seconds a new window may need until the test has put it behind the others
LARGE = 64 << 20    # files over this are compared by size and time only


class Limits(ctypes.Structure):     # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    _fields_ = [('times', ctypes.c_int64 * 2), ('flags', wintypes.DWORD), ('sets', ctypes.c_size_t * 2), ('most', wintypes.DWORD),
                ('affinity', ctypes.c_size_t), ('priority', wintypes.DWORD * 2), ('counters', ctypes.c_uint64 * 6), ('memory', ctypes.c_size_t * 4)]


def program_of(process):
    """The file of a process, '' when it has ended."""
    handle = kernel.OpenProcess(QUERY_LIMITED, False, process)
    if not handle:
        return ''
    name, length = ctypes.create_unicode_buffer(1024), wintypes.DWORD(1024)
    right = kernel.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(length))
    kernel.CloseHandle(handle)
    return name.value if right else ''


class Job:
    """All programs of the run and what they start. They end when it is closed, also when the runner itself is ended."""

    def __init__(self):
        self.handle = kernel.CreateJobObjectW(None, None)
        limits = Limits(flags=0x2000)       # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if not self.handle or not kernel.SetInformationJobObject(self.handle, 9, ctypes.byref(limits), ctypes.sizeof(limits)):
            raise ctypes.WinError(ctypes.get_last_error())

    def add(self, process):
        if not kernel.AssignProcessToJobObject(self.handle, int(process._handle)):
            raise ctypes.WinError(ctypes.get_last_error())

    def has(self, process):
        handle, inside = kernel.OpenProcess(QUERY_LIMITED, False, process), wintypes.BOOL()
        if handle:
            kernel.IsProcessInJob(handle, self.handle, ctypes.byref(inside))
            kernel.CloseHandle(handle)
        return bool(inside.value)

    def stop_program(self, process):
        handle = kernel.OpenProcess(1, False, process)      # PROCESS_TERMINATE
        if handle:
            kernel.TerminateProcess(handle, 1)
            kernel.CloseHandle(handle)

    def stop_all(self):
        kernel.TerminateJobObject(self.handle, 1)

    def running(self):
        class List(ctypes.Structure):       # JOBOBJECT_BASIC_PROCESS_ID_LIST
            _fields_ = [('assigned', wintypes.DWORD), ('listed', wintypes.DWORD), ('ids', ctypes.c_size_t * 4096)]
        found = List()
        if not kernel.QueryInformationJobObject(self.handle, 3, ctypes.byref(found), ctypes.sizeof(found), None):
            raise ctypes.WinError(ctypes.get_last_error())
        return [int(process) for process in found.ids[:found.listed]]

    def end(self):
        """Ends what still runs and tells which programs that were. conhost only holds the output of another program,
        vctip is Microsoft's: their linker starts it when something is built and it ends some minutes later."""
        names = {process: program_of(process) for process in self.running()}
        kernel.TerminateJobObject(self.handle, 1)
        return sorted(Path(name).name for name in names.values() if name and Path(name).name.lower() not in ('conhost.exe', 'vctip.exe'))


def screens():
    """(left, top, right, bottom, is the main one) of each, in the order of Windows.Forms, whose last one the tests use."""
    found = []

    def each(_, __, edges, ___):
        e = edges.contents
        found.append((e.left, e.top, e.right, e.bottom, e.left == e.top == 0))
        return True
    user.EnumDisplayMonitors(None, None, EachScreen(each), 0)
    return found


def test_screen():
    """The screen for test windows, None when there is only the user's own."""
    last = screens()[-1]
    return None if last[4] else last


class WindowWatch(threading.Thread):
    """Notes in `focus` and `place` what the job's windows do wrong. A program whose window gets the focus is ended at once, and all of them when the screen for
    tests goes away: then the user has started to use it (2026-12-31: a game on the only screen left, and test windows got its focus)."""

    def __init__(self, job, other_tests=()):
        """other_tests: folders whose programs are tests of somebody else at the same time, no windows of the user"""
        super().__init__(daemon=True)
        self.job, self.focus, self.place = job, [], []
        self.had_screen, self.screen_gone = test_screen() is not None, False
        self.other_tests = tuple(str(Path(folder)).lower() + '\\' for folder in other_tests)
        self.wrong_since, self.windows, self.stopped = {}, set(), threading.Event()

    def on_focus(self, _, __, window, *___):
        process = wintypes.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(process))
        if process.value and self.job.has(process.value):
            self.focus.append(f'{Path(program_of(process.value)).name}: "{title(window)}"')
            self.job.stop_program(process.value)

    def look(self):
        screen, ours, theirs = test_screen(), [], []
        if self.had_screen and not screen:
            self.screen_gone = True
            self.job.stop_all()
            return

        def each(window, _):    # from the top one down
            edges, hidden, process = wintypes.RECT(), wintypes.DWORD(), wintypes.DWORD()
            # nobody sees a window that is layered, lets clicks through and is never activated: winit has one for its messages
            if user.IsWindowVisible(window) and not user.IsIconic(window) and user.GetWindowLongW(window, -20) & UNSEEN != UNSEEN:
                user.GetWindowRect(window, ctypes.byref(edges))
                dwm.DwmGetWindowAttribute(window, 14, ctypes.byref(hidden), 4)      # DWMWA_CLOAKED: on another desktop, or a sleeping app
                if edges.right > edges.left and edges.bottom > edges.top and not hidden.value:
                    user.GetWindowThreadProcessId(window, ctypes.byref(process))
                    place = (edges.left, edges.top, edges.right, edges.bottom)
                    if self.job.has(process.value):
                        ours.append((window, place, len(theirs)))
                    elif title(window) and class_of(window) not in ('Progman', 'WorkerW') \
                            and not program_of(process.value).lower().startswith(self.other_tests):      # the desktop itself is below everything
                        theirs.append((window, place))
            return True
        user.EnumWindows(EachWindow(each), 0)
        now = time.monotonic()
        for window, place, above in ours:
            self.windows.add(window)
            wrong = None
            if screen and not (screen[0] <= place[0] and place[2] <= screen[2] and screen[1] <= place[1] and place[3] <= screen[3]):
                wrong = f'not on the test screen: {place}'
            else:
                covered = [title(other) for other, at in theirs[above:] if at[0] < place[2] and place[0] < at[2] and at[1] < place[3] and place[1] < at[3]]
                if covered:
                    wrong = f'lies over {len(covered)} windows that are not ours, of {len(theirs)}: {covered}'
            if not wrong:
                self.wrong_since.pop(window, None)
            elif now - self.wrong_since.setdefault(window, now) > GRACE and self.wrong_since[window] != float('inf'):
                self.place.append(f'"{title(window)}": {wrong}')
                self.wrong_since[window] = float('inf')     # once for each window

    def run(self):
        callback = OnEvent(self.on_focus)
        hook = user.SetWinEventHook(3, 3, None, callback, 0, 0, 0)      # EVENT_SYSTEM_FOREGROUND, out of context: this thread gets it as a message
        message, next_look = wintypes.MSG(), 0
        while not self.stopped.is_set():
            while user.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
                user.DispatchMessageW(ctypes.byref(message))
            if time.monotonic() >= next_look:
                self.look()
                next_look = time.monotonic() + .25
            user.MsgWaitForMultipleObjects(0, None, False, 50, 0x4FF)
        user.UnhookWinEvent(hook)
        if not hook:
            self.focus.append('the watch for the focus could not start')

    def stop(self):
        self.stopped.set()
        self.join(10)


def title(window):
    text = ctypes.create_unicode_buffer(200)
    user.InternalGetWindowText(window, text, 200)   # asks Windows and not the program, which may hang
    return text.value


def class_of(window):
    text = ctypes.create_unicode_buffer(200)
    user.GetClassNameW(window, text, 200)
    return text.value


def documents():
    path = ctypes.create_unicode_buffer(260)
    ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, path)      # CSIDL_PERSONAL, as documents_data_dir in the port's release.rs
    return Path(path.value)


def places_of_the_user(own_build, more=()):
    """Saves, settings, mods and Steam shortcuts of the person who uses this PC."""
    places = [documents() / 'DbFusions', Path(os.environ['APPDATA']) / 'zakuro', own_build / 'documents', own_build / 'save_backups', *map(Path, more)]
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Software\Valve\Steam') as key:
            places += Path(winreg.QueryValueEx(key, 'SteamPath')[0]).glob('userdata/*/config/shortcuts.vdf')
    except OSError:
        pass    # no Steam
    return places


def state_of(places):
    """file -> what it holds"""
    files = [file for place in places for file in ([place] if place.is_file() else place.rglob('*') if place.is_dir() else ())]

    def one(file):
        try:
            if not file.is_file():
                return None
            about = file.stat()
            if about.st_size > LARGE:
                return f'{about.st_size} {about.st_mtime_ns}'
            with open(file, 'rb') as data:
                return hashlib.file_digest(data, 'sha256').hexdigest()
        except OSError as error:
            return f'not readable: {type(error).__name__}'
    with ThreadPoolExecutor(4) as pool:
        return {str(file): state for file, state in zip(files, pool.map(one, files)) if state}


def changes(before, after):
    return [f'{"new" if file not in before else "gone" if file not in after else "changed"}: {file}'
            for file in sorted(before.keys() | after.keys()) if before.get(file) != after.get(file)]
