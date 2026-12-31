"""weft remote agent - python standard library only.

Started as `python3 -u -c "import sys;exec(sys.stdin.buffer.read(int(sys.stdin.buffer.readline())))"`
over `ssh -T`: this source arrives on stdin and lives only in memory, nothing
is written to the remote disk.  It is deliberately thin: it only does what has
to happen on the remote machine (file system access, process table, running
POSIX tools).  Rendering, editing, filtering, sorting, completion ranking and
history all happen locally in weft.

Protocol: one JSON object per line in both directions.
    -> {"id": 7, "op": "list", "path": "/etc"}
    <- {"id": 7, "ok": true, "entries": [...]}
"""

import base64
import json
import os
import signal
import socket
import stat
import subprocess
import sys
import threading
import time

MAX_READ = 8 * 1024 * 1024
_out = sys.stdout.buffer
_lock = threading.Lock()


def send(obj):
    data = json.dumps(obj, ensure_ascii=False).encode("utf-8", "replace") + b"\n"
    with _lock:
        _out.write(data)
        _out.flush()


def _path(p):
    p = p or "."
    # Windows python behind an msys/cygwin shell sees /c/Users style paths;
    # a Windows host's PowerShell says /C:/Users (its folder, OSC 7).
    if os.name == "nt" and len(p) >= 3 and p[0] == "/" and p[1].isalpha() and p[2] == ":":
        p = p[1:]
    elif os.name == "nt" and len(p) >= 3 and p[0] == "/" and p[2] == "/" and p[1].isalpha():
        p = p[1] + ":" + p[2:]
    return os.path.abspath(os.path.expanduser(p))


def op_hello(req):
    return {
        "home": os.path.expanduser("~"),
        "cwd": os.getcwd(),
        "host": socket.gethostname(),
        "user": _user(),
        "platform": sys.platform,
        "python": sys.version.split()[0],
        "pid": os.getpid(),
    }


def op_list(req):
    d = _path(req.get("path"))
    hidden = bool(req.get("hidden"))
    out = []
    with os.scandir(d) as it:
        for e in it:
            if not hidden and e.name.startswith("."):
                continue
            try:
                st = e.stat(follow_symlinks=True)
                isdir = stat.S_ISDIR(st.st_mode)
                size, mtime = st.st_size, int(st.st_mtime)
            except OSError:
                isdir, size, mtime = False, 0, 0
            item = {"n": e.name, "d": isdir, "l": e.is_symlink(), "s": 0 if isdir else size, "m": mtime}
            if req.get("mode"):
                try:
                    item["p"] = stat.filemode(e.stat(follow_symlinks=False).st_mode)
                except OSError:
                    item["p"] = ""
            out.append(item)
    if req.get("ignored") is False:
        drop = _git_ignored(d, [x["n"] for x in out])
        out = [x for x in out if x["n"] not in drop]
    return {"path": d, "entries": out}


def _args(args):
    """A command's arguments as bytes on POSIX (text as UTF-8, a name as
    the OS gave it): Python 3.6 with no locale made only ASCII ones, and a
    search for é or a folder named in Korean failed."""
    if os.name == "nt":
        return args
    return [a if isinstance(a, bytes) else a.encode("utf-8", "surrogateescape") for a in args]


def _git_ignored(d, names):
    """The names in folder `d` that git ignores (.gitignore and friends);
    none outside a repository or without git."""
    if not names:
        return set()
    by_bytes = dict((n.encode("utf-8", "surrogateescape"), n) for n in names)
    try:
        p = subprocess.run(_args(["git", "-C", d, "check-ignore", "-z", "--stdin"]), input=b"\0".join(by_bytes),
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return set()
    # 0: some ignored, 1: none, 128: not a repository.
    if p.returncode != 0:
        return set()
    return set(by_bytes[x] for x in p.stdout.split(b"\0") if x in by_bytes)


def op_stat(req):
    p = _path(req.get("path"))
    try:
        st = os.stat(p)
    except FileNotFoundError:
        return {"path": p, "exists": False}
    except NotADirectoryError:
        return {"path": p, "exists": False}
    return {"path": p, "exists": True, "dir": stat.S_ISDIR(st.st_mode), "size": st.st_size, "mtime": st.st_mtime}


def _user():
    # The OS's word for it (USER, LOGNAME, USERNAME or the password
    # database), not one environment variable's.
    try:
        import getpass
        return getpass.getuser()
    except Exception:
        return ""


def op_read(req):
    p = _path(req.get("path"))
    # A folder, told as one (not by an exception's name: Windows' Python
    # raises PermissionError for it, and it was opened as a file).
    if os.path.isdir(p):
        return {"path": p, "is_dir": True}
    st = os.stat(p)
    # A device or a pipe (/dev/zero: size 0, and endless) would be read
    # until memory runs out (the agent gone), or for ever.
    if not stat.S_ISREG(st.st_mode):
        raise ValueError("not a regular file")
    most = int(req.get("max", MAX_READ))
    if st.st_size > most:
        raise ValueError("file too large (%d bytes)" % st.st_size)
    with open(p, "rb") as f:
        raw = f.read(most + 1)
    if len(raw) > most:
        raise ValueError("file too large (over %d bytes)" % most)
    res = {"path": p, "size": len(raw), "mtime": st.st_mtime}
    try:
        res["text"] = raw.decode("utf-8")
    except UnicodeDecodeError:
        res["b64"] = base64.b64encode(raw).decode()
    return res


def op_write(req):
    p = _path(req.get("path"))
    expect = req.get("expect_mtime")
    if expect is not None and os.path.exists(p) and not req.get("force"):
        cur = os.stat(p).st_mtime
        if abs(cur - float(expect)) > 1e-6:
            return {"path": p, "conflict": True, "mtime": cur}
    data = base64.b64decode(req["b64"]) if "b64" in req else req.get("text", "").encode("utf-8")
    # Write in place so ownership, mode and hard links of the user's file are
    # kept. A write that fails once it began (a full disk) has cut the file
    # short: said, the text still in the editor to save.
    f = open(p, "wb")
    try:
        with f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
    except OSError as e:
        raise OSError("%s (the file on disk may now be cut short; the text is still in the editor: save it again, or elsewhere)" % e)
    return {"path": p, "size": len(data), "mtime": os.stat(p).st_mtime}


# File transfer (weft relays chunks between any two hosts, this one being
# either end): what a path holds, then chunks read from or written at an
# offset. Writes go to a ".weft-part" file renamed into place at the end,
# so a transfer cut short never leaves a half file under the real name.
MAX_CHUNK = 4 * 1024 * 1024


def op_walk(req):
    p = _path(req.get("path"))
    if not os.path.isdir(p):
        return {"dir": False, "items": [{"p": "", "s": os.path.getsize(p), "d": False}]}
    items = []

    def unreadable(e):
        raise e

    for root, dirs, files in os.walk(p, onerror=unreadable):
        dirs.sort()
        rel = os.path.relpath(root, p)
        rel = "" if rel == "." else rel.replace(os.sep, "/")
        if rel:
            items.append({"p": rel, "s": 0, "d": True})
        for name in sorted(files):
            try:
                size = os.path.getsize(os.path.join(root, name))
            except OSError:
                continue  # a broken link
            items.append({"p": rel + "/" + name if rel else name, "s": size, "d": False})
    return {"dir": True, "items": items}


def op_rchunk(req):
    p = _path(req.get("path"))
    off = int(req.get("off", 0))
    n = min(int(req.get("len", MAX_CHUNK)), MAX_CHUNK)
    with open(p, "rb") as f:
        size = os.fstat(f.fileno()).st_size
        f.seek(off)
        raw = f.read(n)
    return {"b64": base64.b64encode(raw).decode(), "n": len(raw), "eof": off + len(raw) >= size, "size": size}


def op_wchunk(req):
    p = _path(req.get("path"))
    off = int(req.get("off", 0))
    data = base64.b64decode(req.get("b64", ""))
    with open(p, "r+b" if off > 0 else "wb") as f:
        f.seek(off)
        f.write(data)
    return {"n": len(data)}


def op_finish(req):
    part = _path(req.get("part"))
    if req.get("abort"):
        try:
            os.remove(part)
        except OSError:
            pass
        return {}
    os.replace(part, _path(req.get("path")))
    return {}


def op_mkdirs(req):
    root = _path(req.get("root"))
    os.makedirs(root, exist_ok=True)
    for d in req.get("dirs", []):
        os.makedirs(os.path.join(root, d), exist_ok=True)
    return {}


def op_mkdir(req):
    p = _path(req.get("path"))
    os.mkdir(p)
    return {"path": p}


def op_create(req):
    p = _path(req.get("path"))
    # O_EXCL: never over a file that exists.
    os.close(os.open(p, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o666))
    return {"path": p}


def op_rename(req):
    src, dst = _path(req.get("from")), _path(req.get("to"))
    # rename() replaces silently: never onto something else. (The same
    # file under another spelling: only its letters' case changes.)
    if os.path.lexists(dst) and not (os.path.exists(src) and os.path.samefile(src, dst)):
        raise OSError("%s already exists" % os.path.basename(dst))
    os.rename(src, dst)
    return {"path": dst}


def op_delete(req):
    if not str(req.get("path") or "").strip():
        raise OSError("refusing to delete a root")
    p = _path(req.get("path"))
    if os.path.dirname(p) == p:
        raise OSError("refusing to delete a root")
    if req.get("trash"):
        _trash(p, os.path.expanduser("~"), sys.platform == "darwin")
        return {"path": p, "trashed": True}
    if os.path.isdir(p) and not os.path.islink(p):
        import shutil
        shutil.rmtree(p)  # links inside are removed, not followed
    else:
        os.remove(p)
    return {"path": p, "trashed": False}


def _trash(p, home, mac):
    """Move p to the trash, as weft does on this PC (host.rs, to_trash):
    macOS' ~/.Trash (or the disk's .Trashes/<uid>); elsewhere the
    freedesktop.org trash, which file managers show and put back from:
    $XDG_DATA_HOME/Trash on the home's disk, else the disk's own
    .Trash/<uid> (a sticky folder made for it) or .Trash-<uid>. Not on
    Windows: over ssh there is no one to ask about what the Recycle Bin
    will not take, and it would go for good, unasked."""
    if os.name == "nt":
        raise OSError("no Recycle Bin over ssh: delete it for good instead")
    import stat as st, time
    from urllib.parse import quote
    dev = os.lstat(p).st_dev
    uid = os.getuid()

    def same_disk(d):
        try:
            return os.stat(d).st_dev == dev
        except OSError:
            return False

    def top():
        t = p
        while os.path.dirname(t) != t and same_disk(os.path.dirname(t)):
            t = os.path.dirname(t)
        return t

    name = os.path.basename(p)

    def names():
        yield name
        k = 2
        while True:
            yield "%s.%d" % (name, k)
            k += 1

    if mac:
        trash = os.path.join(home, ".Trash") if same_disk(home) else os.path.join(top(), ".Trashes", str(uid))
        os.makedirs(trash, exist_ok=True)
        for n in names():
            to = os.path.join(trash, n)
            if not os.path.lexists(to):
                os.rename(p, to)
                return
    data = os.environ.get("XDG_DATA_HOME") or ""
    if not data.startswith("/"):
        data = os.path.join(home, ".local", "share")
    if same_disk(data) or (not os.path.exists(data) and same_disk(home)):
        trash, rel = os.path.join(data, "Trash"), None
    else:
        rel = top()
        shared = os.path.join(rel, ".Trash")
        sticky = os.path.isdir(shared) and not os.path.islink(shared) and os.lstat(shared).st_mode & st.S_ISVTX
        trash = os.path.join(shared, str(uid)) if sticky else os.path.join(rel, ".Trash-%d" % uid)
    for d in ("files", "info"):
        os.makedirs(os.path.join(trash, d), exist_ok=True)
    shown = os.path.relpath(p, rel) if rel else p
    info = "[Trash Info]\nPath=%s\nDeletionDate=%s\n" % (quote(shown, safe="/-_.~"), time.strftime("%Y-%m-%dT%H:%M:%S"))
    for n in names():
        info_file = os.path.join(trash, "info", n + ".trashinfo")
        try:
            fd = os.open(info_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        except FileExistsError:
            continue
        with os.fdopen(fd, "w") as f:
            f.write(info)
        try:
            os.rename(p, os.path.join(trash, "files", n))
        except OSError:
            os.remove(info_file)
            raise
        return


def _lsof_holders(devs):
    """lsof's holders of each of `devs` ({dev: [(pid, user, command)]}),
    where there is no /proc (macOS, BSD): one lsof for them all (one each
    took seconds apiece on a Mac)."""
    import subprocess
    found = dict((d, []) for d in devs)
    if not devs:
        return found
    name_of = {}
    for d in devs:
        name_of[d] = name_of[os.path.realpath(d)] = d
    try:
        out = subprocess.run(["lsof", "-FpcLn"] + list(devs), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, universal_newlines=True, timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        return found
    cur = None
    for line in out.splitlines():
        k, v = line[:1], line[1:]
        if k == "p":
            cur = [v, "?", ""] if v.isdigit() and int(v) != os.getpid() else None
        elif cur is not None and k == "c":
            cur[2] = v
        elif cur is not None and k == "L":
            cur[1] = v
        elif cur is not None and k == "n" and v in name_of:
            held = found[name_of[v]]
            if not any(h[0] == cur[0] for h in held):
                held.append(cur)
    return dict((d, [tuple(h) for h in hs]) for d, hs in found.items())


def _port_holders(devs):
    """Other processes with each serial port open ({dev: [{pid, user,
    cmd}]}), and the pid in a lock file (minicom, screen…). Other users'
    processes show only to root. Every process's open files are read once
    for all the ports, by their links (as each port's realpath over them
    all: a second or more on a busy host). Without /proc (macOS): lsof."""
    if not os.path.isdir("/proc/self/fd"):
        return dict((d, [{"pid": int(p), "user": u, "cmd": c[:200]} for p, u, c in hs]) for d, hs in _lsof_holders(devs).items())
    dev_of = dict((os.path.realpath(d), d) for d in devs)
    pids = dict((d, []) for d in devs)
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        fds = "/proc/%s/fd" % pid
        try:
            names = os.listdir(fds)
        except OSError:
            continue
        for n in names:
            try:
                d = dev_of.get(os.readlink(fds + "/" + n))
            except OSError:
                continue
            if d is not None and pid not in pids[d]:
                pids[d].append(pid)
    found = {}
    for real, d in dev_of.items():
        held = {}
        for pid in pids[d]:
            try:
                with open("/proc/%s/cmdline" % pid, "rb") as f:
                    cmd = f.read().replace(b"\0", b" ").decode("utf-8", "replace").strip()
                uid = os.stat("/proc/%s" % pid).st_uid
            except OSError:
                continue
            try:
                import pwd
                user = pwd.getpwuid(uid).pw_name
            except Exception:
                user = str(uid)
            held[pid] = {"pid": int(pid), "user": user, "cmd": cmd[:200]}
        for lock in ("/var/lock/LCK..", "/run/lock/LCK.."):
            try:
                with open(lock + os.path.basename(real)) as f:
                    pid = f.read().strip().split()[0]
                if pid not in held and os.path.exists("/proc/%s" % pid):
                    held[pid] = {"pid": int(pid), "user": "?", "cmd": "(lock file)"}
            except (OSError, IndexError):
                pass
        found[d] = list(held.values())
    return found


def op_serial_ports(req):
    """Serial ports (USB adapters, on-board UARTs) with who has them open."""
    import glob
    by_id = {}
    for link in glob.glob("/dev/serial/by-id/*"):
        by_id[os.path.realpath(link)] = os.path.basename(link)
    ports = []
    # Every tty with a device behind it, whatever its driver names it
    # (Linux: /sys/class/tty/<name>/device), those with a stable name, and
    # the call-out side on macOS and the BSDs (cu.*, cua*: they open
    # without waiting for a carrier).
    devs = set()
    for d in glob.glob("/sys/class/tty/*/device"):
        devs.add("/dev/" + os.path.basename(os.path.dirname(d)))
    devs.update(os.path.realpath(link) for link in glob.glob("/dev/serial/by-id/*"))
    for pattern in ("/dev/cu.*", "/dev/cua[!.]*"):
        devs.update(glob.glob(pattern))
    for dev in sorted(d for d in devs if os.path.exists(d)):
        name = os.path.basename(dev)
        if name in ("cu.Bluetooth-Incoming-Port", "cu.debug-console"):
            continue
        # A serial-core port with no UART behind it (most PCs list 32 of
        # them): its type is 0. Told by the kernel, not by a driver's name.
        try:
            with open("/sys/class/tty/%s/type" % name) as f:
                if f.read().strip() == "0":
                    continue
        except OSError:
            pass
        ports.append({"port": dev, "desc": by_id.get(os.path.realpath(dev), "")})
    held = _port_holders([p["port"] for p in ports])
    for p in ports:
        p["holders"] = held.get(p["port"], [])
    return {"ports": ports}


def op_complete(req):
    d = _path(req.get("dir"))
    prefix = req.get("prefix", "")
    names = []
    with os.scandir(d) as it:
        for e in it:
            if e.name.startswith(prefix) and (prefix.startswith(".") or not e.name.startswith(".")):
                try:
                    names.append(e.name + ("/" if e.is_dir() else ""))
                except OSError:
                    names.append(e.name)
    names.sort()
    return {"dir": d, "prefix": prefix, "names": names[:500]}


def _listing(argv, **kw):
    """A process listing program's output: in at most 20 s (a ps stuck on a
    process it can't read was waited on for good), and its failure said
    (a ps without these columns, busybox's, gave an empty list as if the
    host ran nothing)."""
    try:
        r = subprocess.run(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20, check=False, **kw)
    except subprocess.TimeoutExpired:
        raise RuntimeError("%s gave no list in 20 s" % argv[0])
    if r.returncode != 0:
        said = r.stderr.decode("utf-8", "replace").strip().splitlines()
        raise RuntimeError("%s failed: %s" % (argv[0], said[0] if said else "exit %d" % r.returncode))
    return r.stdout.decode("utf-8", "replace")


def _procs_windows():
    """Windows' processes, as op_procs gives them (no CPU %: it takes two
    readings; no user: asking each process for its owner is slow)."""
    # A line each, its fields joined by a tab ([char]9: no escapes to quote).
    script = ("Get-CimInstance Win32_Process | ForEach-Object { @($_.ProcessId, $_.ParentProcessId, $_.WorkingSetSize, "
              "$(if ($_.CreationDate) { [int]((Get-Date) - $_.CreationDate).TotalSeconds } else { 0 }), "
              "$(if ($_.CommandLine) { $_.CommandLine } else { $_.Name })) -join [char]9 }")
    out = _listing(["powershell", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script])
    total, _ = _meminfo()
    rows = []
    for line in out.splitlines():
        parts = line.split("\t", 4)
        if len(parts) < 5:
            continue
        try:
            pid, ppid, ws, secs = int(parts[0]), int(parts[1]), int(parts[2] or 0), int(parts[3] or 0)
        except ValueError:
            continue
        d, rest = divmod(secs, 86400)
        h, rest = divmod(rest, 3600)
        m, s = divmod(rest, 60)
        etime = ("%d-" % d if d else "") + ("%02d:%02d:%02d" % (h, m, s) if d or h else "%02d:%02d" % (m, s))
        rows.append([pid, ppid, "", 0.0, round(100.0 * ws / total, 1) if total else 0.0, etime, parts[4].strip()])
    return rows


def op_procs(req):
    if os.name == "nt":
        return {"procs": _procs_windows()}
    # POSIX ps; the column set is supported by procps and BSD ps alike.
    # In the C locale: numbers with a dot (de_DE's 0,5 was dropped).
    out = _listing(["ps", "-A", "-o", "pid=,ppid=,user=,pcpu=,pmem=,etime=,args="], env=dict(os.environ, LC_ALL="C"))
    rows = []
    for line in out.splitlines():
        parts = line.split(None, 6)
        if len(parts) < 7:
            continue
        pid, ppid, user, cpu, mem, etime, args = parts
        try:
            rows.append([int(pid), int(ppid), user, float(cpu), float(mem), etime, args])
        except ValueError:
            continue
    return {"procs": rows}


def op_kill(req):
    sig = getattr(signal, "SIG" + str(req.get("sig", "TERM")).upper(), signal.SIGTERM)
    os.kill(int(req["pid"]), sig)
    return {"pid": req["pid"]}


def _meminfo():
    if os.name == "nt":
        # GlobalMemoryStatusEx: total and available physical memory.
        try:
            import ctypes

            class MEMORYSTATUSEX(ctypes.Structure):
                _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong), ("ullTotalPhys", ctypes.c_ulonglong),
                            ("ullAvailPhys", ctypes.c_ulonglong), ("ullTotalPageFile", ctypes.c_ulonglong), ("ullAvailPageFile", ctypes.c_ulonglong),
                            ("ullTotalVirtual", ctypes.c_ulonglong), ("ullAvailVirtual", ctypes.c_ulonglong), ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
            st = MEMORYSTATUSEX()
            st.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
                return st.ullTotalPhys, st.ullTotalPhys - st.ullAvailPhys
        except (OSError, AttributeError, ValueError):
            pass
        return None, None
    try:
        info = {}
        with open("/proc/meminfo") as f:
            for line in f:
                k, v = line.split(":", 1)
                info[k] = int(v.split()[0]) * 1024
        total = info.get("MemTotal", 0)
        avail = info.get("MemAvailable", info.get("MemFree", 0))
        return total, total - avail
    except (OSError, ValueError):
        return None, None


def op_sys(req):
    res = {"time": time.time()}
    try:
        res["load"] = list(os.getloadavg())
    except (OSError, AttributeError):
        pass
    total, used = _meminfo()
    if total:
        res["mem_total"], res["mem_used"] = total, used
    try:
        import shutil
        du = shutil.disk_usage(_path(req.get("path")))
        res["disk_total"], res["disk_free"] = du.total, du.free
    except (OSError, AttributeError):
        pass
    try:
        res["ncpu"] = os.cpu_count()
    except Exception:
        pass
    return res


_GREP_SKIP = (".git", "node_modules", "target", "__pycache__")
# Left out too unless what git ignores is searched, as Files leaves them
# out (TREE_SKIP): a virtual environment, a cache, a build's output read
# through took most of a home folder's search.
_GREP_SKIP_MORE = (".venv", "venv", ".cache", ".tox", "dist", "build")


def _grep_skip(ignored):
    """The folders a search leaves out (`ignored`: what git ignores searched)."""
    return _GREP_SKIP if ignored else _GREP_SKIP + _GREP_SKIP_MORE


class _Found(object):
    """A search's lines handed on as they are found, before its answer
    ({"partial": true}, the request's id): a big folder's search showed
    nothing till its end. The first at once, then every 0.3 s, by a timer
    too (lines found and then a long read with none kept back till its
    end). No id: kept to itself. close() before the answer."""

    def __init__(self, rid):
        self.rid, self.new, self.at = rid, [], 0.0
        self.lock = threading.Lock()
        self.done = threading.Event()
        if rid is not None:
            t = threading.Thread(target=self._tick)
            t.daemon = True
            t.start()

    def _tick(self):
        while not self.done.wait(0.3):
            self.flush(False)

    def add(self, hits):
        if self.rid is None:
            return
        with self.lock:
            self.new.extend(hits)
        self.flush(False)

    def flush(self, force=True):
        # (Sent holding it: never one after the answer.)
        with self.lock:
            if self.rid is None or not self.new or (not force and time.time() - self.at < 0.3):
                return
            new, self.new, self.at = self.new, [], time.time()
            send({"id": self.rid, "ok": True, "partial": True, "hits": new})

    def close(self):
        self.done.set()
        self.flush()


def _ignored_files(paths, known):
    """Of `paths` (files), those git ignores, asked from each one's folder
    (its own repository, a nested one too); `known` keeps the answers."""
    by_dir = {}
    for p in paths:
        if p not in known:
            by_dir.setdefault(os.path.dirname(p), []).append(p)
    for d, ps in by_dir.items():
        got = _git_ignored(d or ".", [os.path.basename(p) for p in ps])
        for p in ps:
            known[p] = os.path.basename(p) in got
    return set(p for p in paths if known.get(p))


# grep -E's [:class:] in brackets, as Python's re has them.
_POSIX_CLASSES = {"alpha": "a-zA-Z", "digit": "0-9", "alnum": "a-zA-Z0-9", "upper": "A-Z", "lower": "a-z",
                  "space": "\\s", "blank": " \\t", "xdigit": "0-9A-Fa-f", "word": "\\w", "cntrl": "\\x00-\\x1f\\x7f",
                  "print": "\\x20-\\x7e", "graph": "\\x21-\\x7e", "punct": "!-/:-@\\[-`{-~"}


def _posix_classes(p):
    for k, v in _POSIX_CLASSES.items():
        p = p.replace("[:" + k + ":]", v)
    return p




def _rust_class(p, i):
    """The end of the bracket class at p[i] as Rust reads it (classes in it,
    [:name:] whole), and whether Python's re reads it the same: not with a
    class in it, && -- ~~, \\p{..} or \\x{..}."""
    import re
    n, j, same = len(p), i + 1, True
    depth = 1
    for skip in "^]":
        if p[j:j + 1] == skip:
            j += 1
    while j < n and depth:
        c = p[j]
        if c == "\\":
            # (\W \S, \w \s negated: Python's words and spaces are
            # Rust's but for a few (\u00b2, \x1c): fewer found.)
            if p[j + 1:j + 2] in ("p", "P", "W", "S") or (p[j + 1:j + 2] in ("x", "u", "U") and p[j + 2:j + 3] == "{") or (p[j + 1:j + 2] in ("w", "s") and p[i + 1:i + 2] == "^"):
                same = False
            j += 2
            continue
        if c == "[":
            m = re.match(r"\[:(\^?)[a-z]+:\]", p[j:])
            if m:
                # (Python has no [:^alpha:]: any one character.)
                same = same and not m.group(1)
                j += m.end()
                continue
            depth, same, j = depth + 1, False, j + 1
            for skip in "^]":
                if p[j:j + 1] == skip:
                    j += 1
            continue
        # (|| too: Python warns of it on stderr, taken for the agent's end.)
        if p[j:j + 2] in ("&&", "--", "~~", "||"):
            same = False
        if c == "]":
            depth -= 1
        j += 1
    return j, same


def _rust_re(p):
    """A regex in Rust's syntax (weft's, rg's) as Python's re reads it the
    same, or finds more (weft matches each line again): \\< \\> \\b{start}
    its word boundaries none (Python's words are others: \u00b2 is one),
    \\W \\S wider, (?<name> (?P<name>, \\x{..} the character, \\z \\Z;
    a class Python reads otherwise (one in it, &&, \\p{L}, [:^alpha:]) and
    \\p{..} any one character; flags Python lacks left out, a case flag
    past the start for all of it, (?x) done here wherever it is (its
    spaces and # comments taken out, to its group's end); a repeat of a
    repeat (a**, a*+: Python's error, or its possessive) *; a group's name
    left out (a.b no name of Python's; nothing refers to one); \\w any
    letter past ASCII (Python's has no accents' marks). Python read \\< as
    <, [a-z&&[^m]] as other letters: lines were missed, and nothing said."""
    import re
    out, i, n, icase = [], 0, len(p), False
    # The depth of groups; whether x is on, and the groups that set it:
    # (the depth they end below, what it was before).
    depth, verbose, scopes = 0, False, []
    # After a repeat (1), its lazy ? (2); where the repeats began in out.
    quant, qstart = 0, 0
    while i < n:
        c = p[i]
        was, quant = quant, 0
        if verbose and c in " \t\n\r\f\v":
            i += 1
            quant = was
            continue
        if verbose and c == "#":
            k = p.find("\n", i)
            i = n if k < 0 else k + 1
            quant = was
            continue
        rep = re.match(r"\{[\d\s]*,?[\d\s]*\}", p[i:]) if c == "{" else None
        tok = re.sub(r"\s", "", rep.group()) if rep else c
        if c in "*+?" or (rep and tok != "{}" and tok != "{,}"):
            if c == "?" and was == 1:
                out.append("?")
                quant = 2
            elif was:
                # (A repeat of a repeat: any number of it.)
                del out[qstart:]
                out.append("*")
                quant = 1
            else:
                qstart = len(out)
                out.append(tok)
                quant = 1
            i += rep.end() if rep else 1
            continue
        if c == "\\" and i + 1 < n:
            k = p[i + 1]
            if verbose and k in "pPxuUb":
                # (x: \p {L} is \p{L}.)
                j = i + 2
                while j < n and p[j] in " \t\n\r\f\v":
                    j += 1
                if p[j:j + 1] == "{" and j > i + 2:
                    p = p[:i + 2] + p[j:]
                    n = len(p)
            if k in "<>bB":
                # (A word's edge: none, as weft looks again; its repeats
                # too, an edge or none: \b? was Python's "nothing to
                # repeat", a+\b+ its a++.)
                j = p.find("}", i) if k == "b" and p[i + 2:i + 3] == "{" else -1
                i = j + 1 if j > 0 else i + 2
                while i < n:
                    if verbose and p[i] in " \t\n\r\f\v":
                        i += 1
                        continue
                    m = re.match(r"[*+?]|\{[\d\s]*,?[\d\s]*\}", p[i:])
                    if not m:
                        break
                    i += m.end()
                quant = was
            elif k in "WS":
                out.append("[\\W\\u0080-\\U0010ffff]" if k == "W" else "[\\S\\x1c-\\x1f]")
                i += 2
            elif k in "pP":
                j = p.find("}", i) if p[i + 2:i + 3] == "{" else i + 2
                out.append(".")
                i = (j if j > 0 else n - 1) + 1
            elif k in "xuU" and p[i + 2:i + 3] == "{" and p.find("}", i) > 0:
                j = p.find("}", i)
                try:
                    out.append(re.escape(chr(int(p[i + 3:j], 16))))
                except ValueError:
                    out.append(p[i:j + 1])
                i = j + 1
            elif k == "w":
                out.append("[\\w\\u0080-\\U0010ffff]")
                i += 2
            else:
                out.append(r"\Z" if k == "z" else p[i:i + 2])
                i += 2
            continue
        if c == "[":
            j, same = _rust_class(p, i)
            # (x: its spaces are none in it either.)
            same = same and not verbose
            inner = _posix_classes(p[i + 1:j - 1]).replace(":", "\\:")
            if "\\w" in inner and not inner.startswith("^"):
                inner += "\\u0080-\\U0010ffff"
            out.append("[" + inner + "]" if same else ".")
            i = j
            continue
        if p.startswith("(?", i):
            m = re.match(r"\(\?P?<([^>=!]*)>", p[i:])
            if m:
                out.append("(?:")
                depth += 1
                i += m.end()
                continue
            m = re.match(r"\(\?([a-zA-Z-]*)([:)])", p[i:])
            if m:
                on, _, off = m.group(1).partition("-")
                kept = "".join(f for f in m.group(1) if f in "ims-").rstrip("-")
                if m.group(2) == ":":
                    out.append("(?" + kept + ":" if kept and kept != "-" else "(?:")
                    depth += 1
                elif i == 0 and kept and "-" not in kept:
                    out.append("(?" + kept + ")")
                else:
                    # (Python takes a flag only at the start: any case for
                    # all of it finds more; s, m no matter in a line.)
                    icase = icase or "i" in on
                if "x" in on or "x" in off:
                    # (x here, to the end of the group it is in or opens.)
                    scopes.append((depth, verbose))
                    verbose = "x" in on
                i += m.end()
                continue
        if c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            while scopes and depth < scopes[-1][0]:
                verbose = scopes.pop()[1]
        out.append(c)
        i += 1
    return ("(?i)" if icase else "") + "".join(out)


def _asks_cr(p):
    """Does a regex ask for a \\r (\\r$: the CRLF lines)? Then its lines end
    as the file has them, \\r and all. Escape by escape, as find.rs's
    asks_cr: \\r, \\x0d, \\x{D}, \\u000d, the character itself."""
    i, n = 0, len(p)
    while i < n:
        c = p[i]
        i += 1
        if c == "\r":
            return True
        if c != "\\" or i >= n:
            continue
        k = p[i]
        i += 1
        if k == "r":
            return True
        if k in "xuU":
            if p[i:i + 1] == "{":
                j = p.find("}", i)
                digits, i = (p[i + 1:j], j + 1) if j >= 0 else (p[i + 1:], n)
            else:
                j = i
                while j < n and j - i < {"x": 2, "u": 4, "U": 8}[k] and p[j] in "0123456789abcdefABCDEF":
                    j += 1
                digits, i = p[i:j], j
            try:
                if int(digits.strip(), 16) == 13:
                    return True
            except ValueError:
                pass
    return False


def _in_turn(pattern, flags):
    """A pattern of pieces joined by .* (a glob's, a fuzzy word's letters)
    as each piece found after the one before, or None: as one regex,
    Python's re tried every way to place them on a long line without them
    (a 7-letter fuzzy word on a minified line did not end in 3 minutes)."""
    import re
    pieces = [p for p in pattern.split(".*") if p]
    if len(pieces) < 2:
        return None
    try:
        rxs = [re.compile(_posix_classes(p), flags) for p in pieces]
    except re.error:
        return None

    def search(line):
        at = 0
        for rx in rxs:
            m = rx.search(line, at)
            if m is None:
                return False
            at = m.end()
        return True
    return search


def _grep_python(root, pattern, icase, hidden, limit, line_max=400, ignored=True, stop=None, found=None, in_turn=False, cr=False):
    """grep -rnIE in Python, where there is no grep (a Windows host): the
    same folders left out, binary files skipped, the pattern as Python's re
    reads it (the extended syntax grep -E has, near enough); what git
    ignores too unless `ignored`. `in_turn`: its pieces joined by .*
    looked for one after another (see _in_turn). Lines as rg's: parted at
    \n alone, a \r before it left out unless `cr` (asked for)."""
    import re
    flags = re.IGNORECASE if icase else 0
    search = _in_turn(pattern, flags) if in_turn else None
    if search is None:
        search = re.compile(_posix_classes(pattern), flags).search
    hits = []
    # Folders in a repository: git asked what in them it ignores.
    in_repo = {}
    if not ignored:
        try:
            in_repo[root] = subprocess.run(_args(["git", "-C", root, "rev-parse", "--is-inside-work-tree"]), stdout=subprocess.PIPE,
                                           stderr=subprocess.DEVNULL, timeout=10).returncode == 0
        except (OSError, subprocess.SubprocessError):
            in_repo[root] = False
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in _grep_skip(ignored) and (hidden or not d.startswith(".")))
        if not ignored:
            repo = in_repo.get(dirpath, False) or os.path.exists(os.path.join(dirpath, ".git"))
            if repo:
                drop = _git_ignored(dirpath, dirnames + filenames)
                dirnames[:] = [d for d in dirnames if d not in drop]
                filenames = [f for f in filenames if f not in drop]
            for d in dirnames:
                in_repo[os.path.join(dirpath, d)] = repo
        for name in sorted(filenames):
            if stop is not None and stop.is_set():
                return hits
            if not hidden and name.startswith("."):
                continue
            path = os.path.join(dirpath, name)
            try:
                with open(path, "rb") as f:
                    data = f.read(16 * 1024 * 1024)
            except OSError:
                continue
            if b"\0" in data[:8192]:
                continue
            # (splitlines() parted at \f, \x1c,   and the like too: the
            # line numbers were not the file's.)
            lines = data.decode("utf-8", "replace").split("\n")
            if lines and lines[-1] == "":
                lines.pop()
            for num, line in enumerate(lines, 1):
                if not cr and line.endswith("\r"):
                    line = line[:-1]
                if search(line):
                    hits.append([path, num, line[:line_max]])
                    if found is not None:
                        found.add(hits[-1:])
                    if len(hits) >= limit:
                        return hits
    return hits


_UTF8_ENV = []


def _utf8_env():
    """The environment grep runs in: as it is, with a UTF-8 locale if it
    has none (a command run by ssh often has no LANG: grep -i then knows
    only A-Z's case, and é did not find É), the first the host has."""
    if _UTF8_ENV:
        return _UTF8_ENV[0]
    env = None
    cur = os.environ.get("LC_ALL") or os.environ.get("LC_CTYPE") or os.environ.get("LANG") or ""
    if os.name != "nt" and "utf-8" not in cur.lower() and "utf8" not in cur.lower():
        try:
            have = subprocess.run(["locale", "-a"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10).stdout.decode("utf-8", "replace").split()
        except (OSError, subprocess.SubprocessError):
            have = []
        for name in ("C.UTF-8", "C.utf8", "en_US.UTF-8", "en_US.utf8", "UTF-8"):
            if name in have:
                env = dict(os.environ)
                env["LC_ALL"] = name
                break
    _UTF8_ENV.append(env)
    return env


def _ere_crlf(p):
    """An extended regex whose $ also ends a line before a \\r (a file with
    Windows line ends, which grep keeps in the line): each $ outside a
    bracket and not escaped, as \\r?$."""
    out, i, n = [], 0, len(p)
    while i < n:
        c = p[i]
        if c == "\\" and i + 1 < n:
            out.append(p[i:i + 2])
            i += 2
            continue
        if c == "[":
            # To its ], a ] first (or after ^) being in it; [:class:] whole.
            j = i + 1
            if j < n and p[j] == "^":
                j += 1
            if j < n and p[j] == "]":
                j += 1
            while j < n and p[j] != "]":
                if p[j] == "[" and j + 1 < n and p[j + 1] in ":.=":
                    k = p.find(p[j + 1] + "]", j + 2)
                    j = k + 2 if k >= 0 else n
                    continue
                j += 1
            out.append(p[i:j + 1])
            i = j + 1
            continue
        out.append("\r?$" if c == "$" else c)
        i += 1
    return "".join(out)


def _drain(stream, keep=4096):
    """Read `stream` to its end on a thread, keeping its first `keep` bytes:
    read only after stdout's end, a program's full stderr pipe (64 KB of
    "Permission denied" from a search of /) stopped it writing, and the
    agent waited on its stdout for good. Returns what gives them, once the
    stream has ended."""
    got = []

    def run():
        size = 0
        for chunk in iter(lambda: stream.read(65536), b""):
            if size < keep:
                got.append(chunk[:keep - size])
                size += len(got[-1])

    t = threading.Thread(target=run, daemon=True)
    t.start()

    def result():
        t.join()
        return b"".join(got)
    return result


def _grep_watch(proc, stop):
    """Kill `proc` once `stop` is set, unless it ended first."""
    if stop is None:
        return
    def watch():
        while proc.poll() is None:
            if stop.wait(0.2):
                try:
                    proc.kill()
                except OSError:
                    pass
                return
    threading.Thread(target=watch, daemon=True).start()


def _grep_rg(rg, root, pattern, icase, hidden, ignored, limit, line_max, stop=None, found=None, cr=False):
    """ripgrep, where the host has it: every core, and what git ignores
    left out by ripgrep itself (not read at all). `cr`: a \r asked for
    (\r$), the lines as the file has them (no --crlf)."""
    if stop is not None and stop.is_set():
        return []  # stopped before it started: not started
    # --crlf: $ before a \r\n too (a file with Windows line ends).
    # --line-buffered: each line as found (to a pipe rg kept them till it
    # had a block, or till its end).
    cmd = [rg, "--no-config", "--no-heading", "--with-filename", "--line-number", "--null", "--color", "never"] + ([] if cr else ["--crlf"]) + [
           "--line-buffered", "--no-ignore-dot", "-g", "!{" + ",".join(_grep_skip(ignored)) + "}/"]
    if icase:
        cmd.append("-i")
    if hidden:
        cmd.append("--hidden")
    if ignored:
        cmd.append("--no-ignore")
    cmd += ["-e", pattern, "--", root]
    proc = subprocess.Popen(_args(cmd), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    _grep_watch(proc, stop)
    errors = _drain(proc.stderr)
    hits = []
    for raw in proc.stdout:
        path, _, rest = raw.partition(b"\0")
        num, _, text = rest.partition(b":")
        if num.isdigit():
            line = text.decode("utf-8", "replace").rstrip("\n")
            hits.append([path.decode("utf-8", "replace"), int(num), (line if cr else line.rstrip("\r"))[:line_max]])
            if found is not None:
                found.add(hits[-1:])
        if len(hits) >= limit:
            proc.kill()
            break
    proc.wait()
    err = errors().decode("utf-8", "replace").strip()
    # As grep: 0 found, 1 none, 2 trouble (a bad pattern; unreadable files
    # alongside hits).
    if proc.returncode not in (0, 1) and not hits and not (stop is not None and stop.is_set()):
        raise ValueError(err.splitlines()[0] if err else "rg failed")
    # Found on every core, in no order: by file and line.
    hits.sort(key=lambda h: (h[0], h[1]))
    return hits


_GREP_KIND = []


def _grep_kind():
    """Which grep the host has: "gnu", "bsd" (macOS'), or None (none, or
    one whose options and patterns are not known: BusyBox's)."""
    if not _GREP_KIND:
        import shutil
        kind = None
        if shutil.which("grep"):
            try:
                p = subprocess.run(["grep", "--version"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=10)
                v = p.stdout.decode("utf-8", "replace")
                kind = "gnu" if "GNU grep" in v else "bsd" if "BSD grep" in v else None
            except (OSError, subprocess.SubprocessError):
                pass
        _GREP_KIND.append(kind)
    return _GREP_KIND[0]


# A backslash class of Rust's regex (Unicode's: \w takes 한, \d takes ٣) as
# GNU grep -E takes no fewer characters, in a UTF-8 locale (weft matches
# every line again): a word character or digit is never a space, a space
# never a letter or digit; an assertion left out.
_GNU_ESCAPES = {"w": "[^[:space:]]", "d": "[^[:space:]]", "s": "[^[:alnum:]_]",
                "W": ".", "D": ".", "S": ".", "b": "", "B": ""}


def _grep_utf8():
    """Whether grep runs in a UTF-8 locale (its own or _utf8_env's): a
    character one character to it, not its bytes. Not on Windows (Git's
    grep is told none)."""
    if os.name == "nt":
        return False
    cur = os.environ.get("LC_ALL") or os.environ.get("LC_CTYPE") or os.environ.get("LANG") or ""
    return _utf8_env() is not None or "utf-8" in cur.lower() or "utf8" in cur.lower()


def _ere_gnu(pattern):
    """A regex for GNU grep -E, its backslash classes outside brackets as
    _GNU_ESCAPES has them."""
    out, i, n, inside = [], 0, len(pattern), False
    while i < n:
        c = pattern[i]
        if inside:
            out.append(c)
            if c == "]" and not (out[-2:-1] == ["["] or out[-3:-1] == ["[", "^"]):
                inside = False
            i += 1
            continue
        if c == "\\" and i + 1 < n:
            d = pattern[i + 1]
            out.append(_GNU_ESCAPES.get(d, c + d))
            i += 2
            continue
        if c == "[":
            inside = True
        out.append(c)
        i += 1
    return "".join(out)


def _ere_lacks(pattern, gnu=False):
    """What in a regex (as weft takes it: Rust's syntax) grep -E would not
    read the same, or "" (escapes but of its special characters, (?...),
    lazy repeats, a backslash class such as \\d or \\p{L}; in brackets
    a backslash and a letter, grep's \\ and that letter). `gnu`: the
    backslash classes _ere_gnu makes for GNU grep in a UTF-8 locale too."""
    i, n, inside = 0, len(pattern), False
    while i < n:
        c = pattern[i]
        if inside:
            # (A backslash in brackets is itself to grep; Rust's nested
            # classes and && -- ~~ grep has not.)
            if c == "\\":
                return "\\ in brackets"
            if c == "[" and pattern[i + 1:i + 2] in (":", ".", "="):
                k = pattern.find(pattern[i + 1] + "]", i + 2)
                i = k + 2 if k >= 0 else n
                continue
            if c == "[":
                return "a class in a class"
            if pattern[i:i + 2] in ("&&", "--", "~~"):
                return pattern[i:i + 2] + " in brackets"
            if c == "]" and not (pattern[i - 1:i] == "[" or pattern[i - 2:i] == "[^"):
                inside = False
            i += 1
            continue
        if c == "[":
            inside = True
            i += 1
            continue
        if c == "\\" and i + 1 < n:
            if pattern[i + 1] not in ".[]()*+?{}|^$\\/-" and not (gnu and pattern[i + 1] in _GNU_ESCAPES):
                return "\\" + pattern[i + 1]
            # \b{start} and the like: no \b to leave out.
            if gnu and pattern[i + 1] in "bB" and pattern[i + 2:i + 3] == "{":
                return "\\" + pattern[i + 1] + "{"
            i += 2
            continue
        if c == "(" and pattern[i + 1:i + 2] == "?":
            return "(?"
        if c in "*+?}" and pattern[i + 1:i + 2] == "?":
            return c + "?"
        i += 1
    return ""


def _grep_grep(root, pattern, icase, hidden, ignored, limit, line_max, stop=None, found=None):
    """grep -rnIE on the folder's entries from inside it; lines of files
    git ignores dropped unless `ignored` (git asked in batches: grep itself
    still reads those files). None when grep itself failed."""
    if stop is not None and stop.is_set():
        return []  # stopped before it started: not started
    # (--line-buffered: as rg's.)
    cmd = ["grep", "-rnIH", "--line-buffered"] + ["--exclude-dir=" + d for d in _grep_skip(ignored)]
    if icase:
        cmd.append("-i")
    # Always extended syntax (-E: ( | + ? are operators, \( a bracket); text
    # as typed comes escaped. On Windows the pattern goes in on stdin: a
    # Windows program starting msys' grep has its backslashes taken out of
    # the command line on the way (Start\( arrived as Start().
    ere = _ere_crlf(pattern)
    cmd += ["-E", "-f", "-"] if os.name == "nt" else ["-E", "-e", ere]
    # The folder's entries, from inside it: what grep prints starts with
    # their names (a whole path "C:/x/a.txt:3:..." was cut at the drive's
    # colon). Without hidden ones, names starting with a dot skipped; grep
    # applies --exclude-dir to the folders it is given too, by any part of
    # their path (so all of ~/.config/x would go): the rule works on names
    # below. The folders always left out taken out here too.
    entries = sorted(e for e in os.listdir(root) if (hidden or not e.startswith(".")) and e not in _grep_skip(ignored))
    if not entries:
        return []
    if not hidden:
        cmd[1:1] = ["--exclude=.*", "--exclude-dir=.*"]
    cmd += ["--"] + entries
    proc = subprocess.Popen(_args(cmd), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=_args([root])[0], env=_utf8_env())
    _grep_watch(proc, stop)
    errors = _drain(proc.stderr)
    try:
        if os.name == "nt":
            proc.stdin.write((ere + "\n").encode("utf-8"))
        proc.stdin.close()
    except OSError:
        pass
    hits = []
    pending = []
    known = {}

    last = [0.0]

    def flush():
        drop = () if ignored else _ignored_files(set(h[0] for h in pending), known)
        kept = [h for h in pending if h[0] not in drop][:max(0, limit - len(hits))]
        hits.extend(kept)
        if found is not None:
            found.add(kept)
        del pending[:]

    for raw in proc.stdout:
        line = raw.decode("utf-8", "replace").rstrip("\n").rstrip("\r")
        path, _, rest = line.partition(":")
        num, _, text = rest.partition(":")
        if num.isdigit():
            pending.append([os.path.join(root, path), int(num), text[:line_max]])
        # Handed on as found; git asked what it ignores of 200 at a time, or
        # of what came in 0.3 s.
        if len(hits) + len(pending) >= limit or ignored is not False or len(pending) >= 200 or time.time() - last[0] >= 0.3:
            flush()
            last[0] = time.time()
        if len(hits) >= limit:
            proc.kill()
            break
    flush()
    del hits[limit:]
    proc.wait()
    errors()
    # 0 found, 1 none; 2 is trouble (unreadable files give it alongside
    # hits); anything else, grep itself failed (not when stopped).
    if proc.returncode not in (0, 1) and not hits and not (stop is not None and stop.is_set()):
        return None
    return hits


# The search going on: [its job, what stops it].
_searching = [None, threading.Event()]
_searching_lock = threading.Lock()


def op_grep_stop(req):
    """Stop the search `job` (not one started since): it answers with what
    it found so far, "stopped"."""
    with _searching_lock:
        if _searching[0] == req.get("job"):
            _searching[1].set()
    return {}


def op_grep(req):
    """A search stops the one before it (each on a thread of its own: one
    asked before it, started after, is stopped at once instead)."""
    stop = threading.Event()
    job = req.get("job")
    with _searching_lock:
        if isinstance(job, int) and isinstance(_searching[0], int) and job < _searching[0]:
            stop.set()
        else:
            _searching[1].set()
            _searching[0], _searching[1] = job, stop
    found = _Found(req.get("id"))
    try:
        res = _grep(req, stop, found)
    finally:
        found.close()
    res["stopped"] = stop.is_set()
    return res


def _grep(req, stop, found=None):
    """Lines under a folder that a pattern finds, by the best the host has:
    rg (ripgrep: Rust's regex, as weft's own, on every core, what git
    ignores not read), else grep where it reads the pattern as weft does,
    else Python. weft matches every line again; "via" and "note" say how
    it was searched, the note shown with the results."""
    pattern = req["pattern"]
    root = _path(req.get("path"))
    # How many lines and how long each: a glob or fuzzy search asks for more
    # ("scan"), weft deciding which of them match.
    limit = int(req.get("scan", req.get("limit", 500)))
    line_max = int(req.get("line_max", 400))
    # What git ignores is searched unless asked not to (as before).
    ignored = req.get("ignored") is not False
    hidden = bool(req.get("hidden"))
    icase = bool(req.get("icase"))
    regex = bool(req.get("regex"))
    literal = pattern if regex else "".join("\\" + c if c in ".[]()*+?{}|^$\\" else c for c in pattern)
    cr = regex and _asks_cr(pattern)
    import shutil
    rg = shutil.which("rg")
    if rg:
        hits = _grep_rg(rg, root, literal, icase, hidden, ignored, limit, line_max, stop, found, cr)
        return {"root": root, "pattern": literal, "hits": hits, "truncated": len(hits) >= limit, "via": "rg"}
    # Why grep is not used for this search ("": it is).
    kind = _grep_kind()
    why = ""
    if not kind:
        why = "its grep is not GNU's or BSD's" if shutil.which("grep") else "it has no grep"
    elif regex and _ere_lacks(pattern, kind == "gnu" and _grep_utf8()):
        why = "grep -E does not read %s as weft does" % _ere_lacks(pattern, kind == "gnu" and _grep_utf8())
    # (What was typed: a fuzzy word's letters come with é and the like, in
    # either case already, which grep then only takes as bytes: more lines,
    # weft matching them again.)
    elif icase and any(ord(c) > 127 for c in ((req.get("match") or {}).get("query") or pattern)) and os.name != "nt" and not _grep_utf8():
        why = "it has no UTF-8 locale for grep to tell the case of letters past A-Z"
    if not why:
        ere = _ere_gnu(literal) if regex and kind == "gnu" and _grep_utf8() else literal
        hits = _grep_grep(root, ere, icase, hidden, ignored, limit, line_max, stop, found)
        if hits is not None:
            note = "No ripgrep (rg) on this host: searched with grep" + ("" if ignored else ", which still reads the files git ignores") + ". With rg there it is faster."
            return {"root": root, "pattern": literal, "hits": hits, "truncated": len(hits) >= limit, "via": "grep", "note": note}
        why = "its grep failed"
    try:
        # A glob's, a fuzzy word's pieces each after the one before.
        in_turn = (req.get("match") or {}).get("mode") in ("Glob", "Fuzzy")
        hits = _grep_python(root, _rust_re(literal) if regex else literal, icase, hidden, limit, line_max, ignored, stop, found, in_turn, cr)
    except Exception as e:
        raise ValueError("bad regex for this host's Python (no rg there): %s" % e if regex else str(e))
    note = "No ripgrep (rg) on this host and %s: searched by weft's agent in Python, slower. With rg there it is fast." % why
    return {"root": root, "pattern": literal, "hits": hits, "truncated": len(hits) >= limit, "via": "python", "note": note}


# Folders listed but not descended into by "tree".
TREE_SKIP = {".git", "node_modules", "target", "__pycache__", ".venv", "venv", ".cache", ".tox", "dist", "build"}


# What a git command may print for weft (a diff of a big file): more is
# cut, and said so.
GIT_MAX = 4 * 1024 * 1024


def op_git(req):
    """git in a folder, its arguments as weft gives them (no shell), with
    what it prints and its exit code: weft reads status, diffs and the rest
    itself. Never asks on a terminal (there is none here)."""
    d = _path(req.get("dir"))
    args = [str(a) for a in req.get("args") or []]
    # Paths as they are ([1] is no pattern, :x no magic).
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0", GIT_EDITOR="true", GIT_LITERAL_PATHSPECS="1", GIT_OPTIONAL_LOCKS="0", LC_ALL="C")
    data = req.get("input")
    try:
        p = subprocess.Popen(_args(["git", "-C", d] + args), stdin=subprocess.PIPE if data is not None else subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, start_new_session=(os.name != "nt"))
    except FileNotFoundError:
        raise OSError("git is not installed there")
    def end():
        # Its group (a hook, gpg with it).
        try:
            if os.name != "nt":
                os.killpg(p.pid, signal.SIGKILL)
            else:
                p.kill()
        except OSError:
            pass

    if data is not None:
        def feed():
            try:
                p.stdin.write(data.encode("utf-8"))
                p.stdin.close()
            except OSError:
                pass
        threading.Thread(target=feed, daemon=True).start()
    errs = []
    reader = threading.Thread(target=lambda: errs.append(p.stderr.read()), daemon=True)
    reader.start()
    # What it prints read up to the most shown, then it is ended (a diff of
    # a 1 GB file never held in memory whole); on a thread, waited for two
    # minutes (a hook's child that keeps the pipe open holds no answer).
    outs = []
    out_reader = threading.Thread(target=lambda: outs.append(p.stdout.read(GIT_MAX + 1)), daemon=True)
    out_reader.start()
    out_reader.join(120)
    late = out_reader.is_alive()
    if late:
        end()
        out_reader.join(5)
    stdout = outs[0] if outs else b""
    cut = len(stdout) > GIT_MAX
    if cut:
        end()
    p.wait()
    reader.join(5)
    if late:
        return {"code": -1, "out": "", "err": "stopped after 2 minutes: it waited for something (a hook, a signing key's passphrase): run it in a terminal", "cut": False}
    stderr = errs[0] if errs else b""
    out = stdout[:GIT_MAX].decode("utf-8", "replace")
    return {"code": 0 if cut else p.returncode, "out": out, "err": stderr.decode("utf-8", "replace")[-4000:], "cut": cut}


def op_tree(req):
    # Every name under a folder, for the file panel filter (matching is local):
    # the nearest first, a folder at a time by depth (at the limit the deepest
    # is cut, not a folder next to the root a big one crowded out); a link to
    # a folder gone into, each real folder once. With "ignored": false what git
    # ignores is left out (and not gone into), as op_list does: git asked once
    # a depth for each repository (the root's, and any found under it). The
    # folders it could not read (no permission) said: the first 20, how many.
    root = _path(req.get("path"))
    hidden = bool(req.get("hidden"))
    ignored = req.get("ignored") is not False
    limit = int(req.get("max", 20000))
    out = []
    unread = []
    seen = {os.path.realpath(root)}
    # (folder, the folder git is asked from, names relative to it)
    level = [("", "")]
    while level:
        found = []
        for rel, base in level:
            try:
                it = os.scandir(os.path.join(root, rel) if rel else root)
            except OSError as e:
                unread.append([rel, e.strerror or str(e)])
                continue
            with it:
                for e in it:
                    if not hidden and e.name.startswith("."):
                        continue
                    try:
                        isdir = e.is_dir()
                    except OSError:
                        isdir = False
                    found.append((rel + "/" + e.name if rel else e.name, e.name, isdir, base))
        drop = set()
        if not ignored:
            for b in sorted(set(f[3] for f in found)):
                names = [f[0][len(b) + 1:] if b else f[0] for f in found if f[3] == b]
                for n in _git_ignored(os.path.join(root, b) if b else root, names):
                    drop.add(b + "/" + n if b else n)
        nxt = []
        for r, name, isdir, base in found:
            if r in drop:
                continue
            out.append([r, isdir])
            if len(out) >= limit:
                return {"root": root, "entries": out, "truncated": True, "unread": unread[:20], "unread_n": len(unread)}
            if isdir and name not in TREE_SKIP:
                path = os.path.join(root, r)
                real = os.path.realpath(path)
                if real not in seen:
                    seen.add(real)
                    if not ignored and os.path.exists(os.path.join(path, ".git")):
                        base = r
                    nxt.append((r, base))
        level = nxt
    return {"root": root, "entries": out, "truncated": False, "unread": unread[:20], "unread_n": len(unread)}


def op_cwd(req):
    # A shell's directory from outside (shells without integration): Linux
    # /proc, else lsof (macOS, BSD).
    pid = int(req["pid"])
    try:
        return {"cwd": os.readlink("/proc/%d/cwd" % pid)}
    except OSError:
        pass
    try:
        out = subprocess.run(["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, universal_newlines=True, timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        out = ""
    for line in out.splitlines():
        if line.startswith("n"):
            return {"cwd": line[1:]}
    raise OSError("cannot read the directory of process %d" % pid)


# Language servers: started here, their messages passed to weft as events
# ({"event": "lsp", "sid": ..., "msg"/"log"/"end": ...}), weft's written to
# them in the order it sent them (lsp_send is taken on the main loop).
_servers = {}
_servers_lock = threading.Lock()
_login_path = []
# Servers asked to stop while still being started (each request runs on a
# thread of its own): not left running once they are.
_lsp_stopped = set()
# A message longer than this is no message (weft's lsp::MAX_BODY).
_LSP_MAX_BODY = 256 << 20


def _lsp_login_path():
    """The login shell's PATH (what the user's terminal has; ssh's command
    runs in a shell that may not read their profile), once."""
    if _login_path:
        return _login_path[0]
    found = ""
    shell = os.environ.get("SHELL")
    if os.name != "nt" and shell:
        try:
            p = subprocess.Popen([shell, "-l", "-c", "printf '\\n@weft-path@%s@\\n' \"$PATH\""], stdin=subprocess.DEVNULL,
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, start_new_session=True)
            try:
                out = p.communicate(timeout=3)[0].decode("utf-8", "replace")
                at = out.rfind("@weft-path@")
                if at >= 0:
                    found = out[at + 11:].split("@")[0]
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(p.pid, signal.SIGKILL)
                except OSError:
                    pass
                p.wait()
        except OSError:
            pass
    _login_path.append(found)
    return found


def _lsp_which(name):
    """A server's program: a path as it is, a name on PATH, the login
    shell's PATH, or the usual install folders."""
    import shutil
    name = os.path.expanduser(name)
    if os.sep in name or "/" in name:
        return name if os.path.isfile(name) else None
    home = os.path.expanduser("~")
    dirs = os.environ.get("PATH", "").split(os.pathsep) + _lsp_login_path().split(os.pathsep)
    dirs += [os.path.join(home, d) for d in (".cargo/bin", ".local/bin", "go/bin", ".npm-global/bin", ".ghcup/bin", ".bun/bin")]
    if os.name == "nt":
        dirs.append(os.path.join(os.environ.get("APPDATA", ""), "npm"))
    else:
        dirs += ["/usr/local/bin", "/opt/homebrew/bin", "/opt/local/bin", "/snap/bin"]
    return shutil.which(name, path=os.pathsep.join(d for d in dirs if d))


def _lsp_kill(proc):
    try:
        if os.name == "nt":
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        else:
            os.killpg(proc.pid, signal.SIGKILL)
    except OSError:
        pass
    try:
        proc.kill()
    except OSError:
        pass


def _lsp_pump(sid, proc):
    buf = bytearray()
    why = "it ended"
    while True:
        try:
            chunk = os.read(proc.stdout.fileno(), 65536)
        except OSError as exc:
            why = str(exc)
            break
        if not chunk:
            break
        buf += chunk
        while True:
            end = buf.find(b"\r\n\r\n")
            if end < 0:
                if len(buf) > 65536:
                    send({"event": "lsp", "sid": sid, "bad": "no header in %d bytes" % len(buf)})
                    del buf[:]
                break
            length = None
            for line in buf[:end].split(b"\r\n"):
                k, _, v = line.partition(b":")
                if k.strip().lower() == b"content-length":
                    try:
                        length = int(v.strip())
                    except ValueError:
                        pass
            if length is None or length < 0 or length > _LSP_MAX_BODY:
                send({"event": "lsp", "sid": sid, "bad": "a header without a length: %r" % bytes(buf[:end][:200])})
                del buf[:end + 4]
                continue
            if len(buf) < end + 4 + length:
                break
            body = bytes(buf[end + 4:end + 4 + length])
            del buf[:end + 4 + length]
            try:
                send({"event": "lsp", "sid": sid, "msg": json.loads(body.decode("utf-8", "replace"))})
            except ValueError as exc:
                send({"event": "lsp", "sid": sid, "bad": "not JSON (%s): %r" % (exc, body[:200])})
    code = proc.wait()
    with _servers_lock:
        if _servers.get(sid, (None,))[0] is proc:
            del _servers[sid]
    send({"event": "lsp", "sid": sid, "end": "%s (exit %s)" % (why, code)})


def _lsp_errors(sid, proc):
    for raw in iter(proc.stderr.readline, b""):
        send({"event": "lsp", "sid": sid, "log": raw.decode("utf-8", "replace").rstrip("\r\n")})


def _lsp_writer(proc, q):
    while True:
        data = q.get()
        if data is None:
            break
        try:
            proc.stdin.write(data)
            proc.stdin.flush()
        except (OSError, ValueError):
            break
    try:
        proc.stdin.close()
    except (OSError, ValueError):
        pass


def op_lsp_start(req):
    """Start a server: the first of `cmds` found (each [program, args...]),
    in `root`; its messages come as events with `sid`."""
    import queue
    sid = req["sid"]
    with _servers_lock:
        if sid in _lsp_stopped:
            _lsp_stopped.discard(sid)
            raise OSError("stopped before it started")
    tried = []
    for cmd in req["cmds"]:
        prog = _lsp_which(cmd[0])
        if prog:
            break
        tried.append(cmd[0])
    else:
        raise OSError("not found: %s" % ", ".join(tried))
    kw = {"creationflags": 0x08000000} if os.name == "nt" else {"start_new_session": True}
    proc = subprocess.Popen(_args([prog] + list(cmd[1:])), cwd=_args([_path(req.get("root"))])[0], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, **kw)
    q = queue.Queue()
    with _servers_lock:
        stopped = sid in _lsp_stopped
        _lsp_stopped.discard(sid)
        old = _servers.pop(sid, None)
        if not stopped:
            _servers[sid] = (proc, q)
    if stopped:
        _lsp_kill(proc)
        raise OSError("stopped before it started")
    if old:
        old[1].put(None)
        _lsp_kill(old[0])
    for fn, args in ((_lsp_writer, (proc, q)), (_lsp_pump, (sid, proc)), (_lsp_errors, (sid, proc))):
        threading.Thread(target=fn, args=args, daemon=True).start()
    return {"path": prog, "args": list(cmd[1:]), "pid": proc.pid}


def lsp_send(req):
    """Weft's message to a server, queued in the order it came (no answer:
    a server gone says so by its end)."""
    with _servers_lock:
        srv = _servers.get(req.get("sid"))
    if srv:
        body = json.dumps(req.get("msg"), ensure_ascii=False).encode("utf-8")
        srv[1].put(b"Content-Length: %d\r\n\r\n" % len(body) + body)


def _lsp_end(proc, q, wait):
    q.put(None)
    deadline = time.time() + wait
    while time.time() < deadline and proc.poll() is None:
        time.sleep(0.05)
    if proc.poll() is None:
        _lsp_kill(proc)


def op_lsp_stop(req):
    """Its input closed; ended (with what it started) if still there in 2 s."""
    with _servers_lock:
        srv = _servers.pop(req["sid"], None)
        if not srv:
            # Still being started (or never was): stopped once it is.
            _lsp_stopped.add(req["sid"])
    if srv:
        _lsp_end(srv[0], srv[1], 2.0)
    return {}


def op_lsp_root(req):
    """A file's project folder, as weft's lsp::root_of finds it: the nearest
    up from it with one of `markers`, else with .git, else its own."""
    d = os.path.dirname(_path(req["path"]))
    for markers in (req.get("markers") or [], [".git"]):
        if not markers:
            continue
        cur = d
        while True:
            if any(os.path.exists(os.path.join(cur, m)) for m in markers):
                return {"root": cur}
            up = os.path.dirname(cur)
            if up == cur:
                break
            cur = up
    return {"root": d}


def op_lines(req):
    """Lines of files (numbered from 1), for a list of places: {path: {n: text}}."""
    out = {}
    for path, nums in req["files"].items():
        want = set(int(n) for n in nums)
        got = {}
        try:
            with open(_path(path), "rb") as f:
                for i, raw in enumerate(f, 1):
                    if i in want:
                        got[str(i)] = raw.decode("utf-8", "replace").rstrip("\r\n")
                    if i >= max(want):
                        break
        except OSError:
            pass
        out[path] = got
    return {"files": out}


def lsp_stop_all():
    with _servers_lock:
        all_ = list(_servers.values())
        _servers.clear()
    for proc, q in all_:
        _lsp_end(proc, q, 1.0)


# Terminals that outlive the connection: a shell held by tmux (a server of
# weft's own, "-L weft", none of the user's sessions or settings), seen
# through its control mode on pipes. weft gets the shell's bytes as they are
# ({"event": "term", "sid": ..., "open"/"out"/"end": ...}) and draws them
# itself: nothing of tmux's own shows.
_terms = {}
_terms_lock = threading.Lock()
_TMUX_MIN = (3, 0)
_TERM_META = ("cursor_x", "cursor_y", "alternate_on", "history_size", "pane_width", "pane_height", "cursor_flag", "insert_flag",
              "keypad_cursor_flag", "keypad_flag", "wrap_flag", "origin_flag", "scroll_region_upper", "scroll_region_lower",
              "mouse_standard_flag", "mouse_button_flag", "mouse_all_flag", "mouse_sgr_flag", "bracket_paste_flag", "pane_pid",
              "alternate_saved_x", "alternate_saved_y")


def _term_name(name):
    """A session's name goes into tmux's command lines: only what weft makes."""
    if not isinstance(name, str) or not name or len(name) > 100 or not all(c.isalnum() and ord(c) < 128 or c in "-_" for c in name):
        raise ValueError("not a name of a terminal: %r" % (name,))
    return name


class _TermTurn:
    """One terminal opened or ended at a time, by any weft's agent: two
    control clients starting at once end tmux 3.3 to 3.5, and with it every
    shell it holds. (The lock is on tmux's own socket folder: no file of
    weft's; it goes with the agent that has it.)"""
    lock = threading.Lock()

    def __init__(self):
        self.fd = None

    def __enter__(self):
        self.lock.acquire()
        try:
            import fcntl
            d = _term_dir()
            try:
                os.mkdir(d, 0o700)
            except OSError:
                pass
            self.fd = os.open(d, os.O_RDONLY)
            end = time.time() + 20
            while time.time() < end:
                try:
                    fcntl.flock(self.fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    time.sleep(0.02)
        except (ImportError, OSError):
            pass
        return self

    def __exit__(self, *exc):
        if self.fd is not None:
            os.close(self.fd)
        self.lock.release()


def _tmux(sock):
    """tmux as weft runs it, or why it cannot be used."""
    prog = None if os.name == "nt" else _lsp_which("tmux")
    if not prog:
        return None, "tmux is not installed there"
    try:
        said = subprocess.run([prog, "-V"], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=10).stdout.decode("utf-8", "replace").strip()
    except (OSError, subprocess.TimeoutExpired) as exc:
        return None, "tmux does not run there: %s" % exc
    num = said.split("-")[-1].split(" ")[-1]
    parts = num.split(".")
    major = "".join(c for c in parts[0] if c.isdigit())
    minor = ""
    for c in parts[1] if len(parts) > 1 else "":
        if not c.isdigit():
            break
        minor += c
    # (A development build says "tmux master": new enough. OpenBSD's own
    # says its system's number: new enough since 6.6.)
    if major and "openbsd" not in said and (int(major), int(minor or 0)) < _TMUX_MIN:
        return None, "%s is too old there (%d.%d or newer is needed)" % ((said,) + _TMUX_MIN)
    return [prog, "-u", "-L", sock or "weft", "-f", "/dev/null"], None


def _term_dir():
    """tmux's own folder of sockets."""
    return os.path.join(os.environ.get("TMUX_TMPDIR") or "/tmp", "tmux-%d" % os.getuid())


def _term_keys():
    """The ssh agent forwarded to this connection, by a name that stays: a
    shell held outlives the connection it began on. (A link beside tmux's
    socket, to the one there is now; it goes with a restart, as tmux.)"""
    now = os.environ.get("SSH_AUTH_SOCK")
    if not now:
        return None
    link = os.path.join(_term_dir(), "weft-ssh-auth")
    try:
        if now != link and os.path.exists(now) and not (os.path.islink(link) and os.readlink(link) == now):
            new = "%s.%d" % (link, os.getpid())
            os.symlink(now, new)
            os.rename(new, link)
        return link if os.path.exists(link) else now
    except OSError:
        return now


def _term_env():
    """A shell held outlives this agent: nothing of an outer tmux in it,
    and the ssh agent as `_term_keys` names it."""
    env = {k: v for k, v in os.environ.items() if k not in ("TMUX", "TMUX_PANE")}
    keys = _term_keys()
    if keys:
        env["SSH_AUTH_SOCK"] = keys
    return env


def _term_run(base, *args):
    return subprocess.run(base + list(args), env=_term_env(), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=15)


def _term_find(base, name):
    """The tmux pane (its number, for as long as it lives) of the terminal
    `name`, by the mark weft put on it: its session may have been renamed,
    its window split, by hand."""
    for last in (False, True):
        p = _term_run(base, "list-panes", "-a", "-F", "#{pane_id} #{@weft}")
        # (Asked just as tmux ends, with its last shell: once more.)
        if last or not (b"server exited" in p.stderr or b"lost server" in p.stderr):
            break
        time.sleep(0.2)
    if p.returncode:
        # No tmux there: none. Anything else is not known: not "ended".
        said = p.stderr.decode("utf-8", "replace").strip()
        if "no server running" in said or "no sessions" in said or ("error connecting" in said and "No such file" in said):
            return None
        raise ValueError("tmux: %s" % (said or p.returncode))
    for line in p.stdout.decode("utf-8", "replace").splitlines():
        pane, _, mark = line.partition(" ")
        if mark == name:
            return pane
    return None


def _term_unescape(data):
    """%output's text: below a space, and a backslash, in octal."""
    if b"\\" not in data:
        return data
    out = bytearray()
    parts = data.split(b"\\")
    out += parts[0]
    for part in parts[1:]:
        try:
            out.append(int(part[:3], 8))
            out += part[3:]
        except ValueError:
            out += b"\\" + part
    return bytes(out)


def _term_idle(pid):
    """Whether the shell `pid` itself has its terminal (it waits at a
    prompt; a command it runs would): None when it cannot be told."""
    try:
        with open("/proc/%d/stat" % pid, "rb") as f:
            v = f.read().rsplit(b")", 1)[1].split()
        return v[2] == v[5]
    except (OSError, IndexError):
        pass
    try:
        v = subprocess.run(["ps", "-o", "pgid=", "-o", "tpgid=", "-p", str(pid)], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=5).stdout.split()
        return v[0] == v[1] if len(v) == 2 else None
    except (OSError, subprocess.TimeoutExpired):
        return None


def _term_opened(lines, nonce, new):
    """What the attaching commands said: how the screen was, as weft's
    terminal needs it to draw it again."""
    parts, cur = {}, None
    for line in lines:
        if line.startswith(nonce):
            cur = line[len(nonce):].split(b" ", 1)
            parts[cur[0]] = [] if len(cur) == 1 else [cur[1]]
            cur = cur[0]
        elif cur is not None:
            parts[cur].append(line)
    meta = (parts.get(b"meta") or [b""])[0].decode("utf-8", "replace").split("|")
    res = {"new": new, "meta": dict((k, int(v)) for k, v in zip(_TERM_META, meta) if v.isdigit())}
    # (The one that runs there: after an upgrade not the one installed.)
    if len(meta) > len(_TERM_META):
        res["version"], res["pane"] = meta[len(_TERM_META)], meta[-1]
    if not new:
        if "pane_pid" in res["meta"]:
            res["idle"] = _term_idle(res["meta"]["pane_pid"])
        res["cwd"] = (parts.get(b"cwd") or [b""])[0].decode("utf-8", "replace")
        for k in ("history", "main", "screen"):
            res[k] = base64.b64encode(b"\n".join(parts.get(k.encode(), []))).decode("ascii")
    return res


def _term_pump(sid, base, name, proc, q, target, nonce, new, settled):
    buf, block, first, at = bytearray(), None, [], 0
    why = ""
    while True:
        try:
            chunk = os.read(proc.stdout.fileno(), 65536)
        except OSError as exc:
            why = str(exc)
            break
        if not chunk:
            break
        buf += chunk
        end = buf.rfind(b"\n")
        if end < 0:
            continue
        lines = bytes(buf[:end]).split(b"\n")
        del buf[:end + 1]
        out = bytearray()
        for line in lines:
            if block is not None:
                # (A line of a pane's text can look like an end: its own
                # has the numbers the begin had.)
                if line in (b"%end " + block, b"%error " + block):
                    if first is not None and line.startswith(b"%error "):
                        # One of the opening's commands refused: it will not
                        # be opened (nothing after it is run).
                        why = b" ".join(first[at:]).decode("utf-8", "replace") or "tmux refused"
                        proc.kill()
                    block = None
                elif first is None:
                    if line.startswith(b"can't find pane"):
                        # Its shell ended, in a window someone split: the
                        # session goes on with the other's.
                        proc.kill()
                else:
                    first.append(line)
                    if line == nonce + b"done":
                        opened = _term_opened(first, nonce, new)
                        target[0] = opened.get("pane") or target[0]
                        send({"event": "term", "sid": sid, "open": opened})
                        first = None
                        settled.set()
            elif line.startswith(b"%begin "):
                block, at = line[7:], len(first or [])
            elif line.startswith(b"%output "):
                # (Not that of a pane someone split off beside it.)
                _, pane, data = line.split(b" ", 2)
                if first is not None or pane == target[0].encode("ascii"):
                    out += _term_unescape(data)
            elif line.startswith((b"%layout-change", b"%window-close", b"%unlinked-window-close")):
                if first is None:
                    q.put(("has-session -t %s\n" % target[0]).encode("ascii"))
            elif line.startswith(b"%exit"):
                why = why or line[6:].decode("utf-8", "replace")
            elif first is not None and line and not line.startswith(b"%"):
                why = why or line.decode("utf-8", "replace")
        if out:
            send({"event": "term", "sid": sid, "out": base64.b64encode(bytes(out)).decode("ascii")})
    proc.wait()
    with _terms_lock:
        if _terms.get(sid, (None,))[0] is proc:
            del _terms[sid]
    try:
        if new and first is not None:
            _term_run(base, "kill-session", "-t", "=" + name)
        gone = _term_find(base, name) is None
    except (OSError, ValueError, subprocess.TimeoutExpired):
        gone = False
    # Not opened at all (its shell gone meanwhile, tmux refused): said so.
    send({"event": "term", "sid": sid, "end": why, "gone": gone, "opened": first is None})
    settled.set()


def op_term_open(req):
    """A terminal held by tmux: the session `name` as it is, or a new one
    running `cmd`. Its screen comes as an "open" event, then its bytes."""
    _term_name(req["name"])
    base, why = _tmux(req.get("sock"))
    if not base:
        return {"none": why}
    with _TermTurn():
        return _term_open(req, base)


def _term_open(req, base):
    import binascii
    import queue
    sid, name = req["sid"], req["name"]
    cols, rows = str(int(req["cols"])), str(int(req["rows"]))
    there = _term_find(base, name)
    new = there is None
    if new and req.get("only"):
        return {"gone": True}
    nonce = b"@" + binascii.hexlify(os.urandom(12)) + b"@"
    n, pane = nonce.decode("ascii"), there or "=%s:" % name
    meta = n + "meta " + "|".join("#{%s}" % k for k in _TERM_META + ("version", "pane_id"))
    if new:
        # One command line: the shell's first bytes come to this client.
        chain = []
        for scope, key, val in (("-g", "status", "off"), ("-g", "prefix", "None"), ("-g", "prefix2", "None"), ("-g", "mouse", "off"),
                                ("-g", "history-limit", str(int(req.get("history") or 20000))), ("-g", "default-terminal", "xterm-256color"),
                                ("-s", "escape-time", "0"), ("-g", "destroy-unattached", "off"), ("-wg", "automatic-rename", "off"),
                                ("-wg", "remain-on-exit", "off"), ("-wg", "aggressive-resize", "off"), ("-g", "default-size", cols + "x" + rows)):
            chain += ["set-option", scope, key, val, ";"]
        # (What it runs is long: from this client's environment, not in the
        # command line, which the server keeps as its own name in `ps`. Out
        # of tmux's again once the shell has it.)
        chain += ["set-option", "-g", "update-environment[90]", "WEFT_CMD", ";", "new-session", "-s", name, "-x", cols, "-y", rows]
        # (Its size weft's to say, not a client's: resize-window makes it so.
        # Set before there is a session, that option ends tmux 3.4.)
        # (tmux's own name for itself out of the shell: there a `tmux` typed
        # is the user's, not this one.)
        chain += ["sh", "-c", "unset TMUX TMUX_PANE TERM_PROGRAM TERM_PROGRAM_VERSION; W=$WEFT_CMD; unset WEFT_CMD; eval \"$W\"", ";", "set-environment", "-gu", "WEFT_CMD", ";", "set-environment", "-u", "-t", "=" + name, "WEFT_CMD", ";", "set-option", "-p", "-t", pane, "@weft", name, ";", "resize-window", "-t", pane, "-x", cols, "-y", rows, ";", "display-message", "-p", "-t", pane, meta, ";", "display-message", "-p", n + "done"]
    else:
        # Sized, attached and read in one go: what comes after is new.
        def grab(what, *args):
            return [";", "display-message", "-p", n + what, ";", "capture-pane", "-p", "-e", "-J", "-t", pane] + list(args)
        info = _term_run(base, "display-message", "-p", "-t", pane, "#{alternate_on}").stdout.strip()
        # (Not sized under a full screen program: tmux keeps the shell's
        # screen, and its cursor, as big as it was until that ends. weft
        # shows it at that size, and then sizes both.)
        chain = [] if info == b"1" else ["resize-window", "-t", pane, "-x", cols, "-y", rows, ";"]
        chain += ["attach-session", "-d", "-t", pane,
                 ";", "display-message", "-p", "-t", pane, meta, ";", "display-message", "-p", "-t", pane, n + "cwd #{pane_current_path}"] + grab("history", "-S", "-", "-E", "-1")
        if info == b"1":
            chain += grab("main", "-a", "-q")
        chain += grab("screen") + [";", "display-message", "-p", n + "done"]
    env = _term_env()
    if new:
        env["WEFT_CMD"] = req["cmd"]
    proc = subprocess.Popen(_args(base[:1] + ["-C"] + base[1:] + chain), env=env, cwd=os.path.expanduser("~"), stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
    q, target = queue.Queue(), [pane]
    with _terms_lock:
        old = _terms.pop(sid, None)
        _terms[sid] = (proc, q, base, target)
    if old:
        old[1].put(None)
    settled = threading.Event()
    for fn, args in ((_lsp_writer, (proc, q)), (_term_pump, (sid, base, name, proc, q, target, nonce, new, settled))):
        threading.Thread(target=fn, args=args, daemon=True).start()
    if not settled.wait(20):
        proc.kill()
        settled.wait(5)
    return {"new": new}


def term_send(req):
    """What is typed, and the terminal's size: in the order they came (on
    the main loop, no answer)."""
    with _terms_lock:
        t = _terms.get(req.get("sid"))
    if not t:
        return
    pane = t[3][0]
    if "cols" in req:
        t[1].put(("resize-window -t %s -x %d -y %d\n" % (pane, int(req["cols"]), int(req["rows"]))).encode("ascii"))
    data = base64.b64decode(req.get("data") or "")
    if b"\r" in data:
        # (Another weft's connection had the link, and is gone.)
        _term_keys()
    for i in range(0, len(data), 1024):
        keys = " ".join("%02x" % b for b in bytearray(data[i:i + 1024]))
        t[1].put(("send-keys -t %s -H %s\n" % (pane, keys)).encode("ascii"))


def op_term_close(req):
    """The terminal let go; `kill`: its shell ended too (by its name: one
    left behind has no sid); `idle`: not one some weft shows. Said when it
    could not be."""
    with _terms_lock:
        t = _terms.pop(req.get("sid"), None)
    if t:
        t[1].put(None)
    if req.get("kill"):
        base, why = _tmux(req.get("sock"))
        if base:
            _term_name(req["name"])
            with _TermTurn():
                pane = _term_find(base, req["name"])
                if pane and req.get("idle") and _term_run(base, "display-message", "-p", "-t", pane, "#{session_attached}").stdout.strip() not in (b"", b"0"):
                    return {"attached": True}
                if pane:
                    # (Its pane: one split off beside it is not weft's.)
                    _term_run(base, "kill-pane", "-t", pane)
                    if _term_find(base, req["name"]):
                        raise ValueError("tmux did not end it")
        elif req.get("sid") is not None:
            raise ValueError(why)
    return {}


def op_term_list(req):
    """The shells held for weft, by any weft."""
    base, why = _tmux(req.get("sock"))
    if not base:
        return {"none": why}
    p = _term_run(base, "list-panes", "-a", "-F", "#{@weft}|#{session_created}|#{session_attached}|#{pane_pid}|#{pane_current_command}|#{pane_current_path}")
    out = []
    for line in p.stdout.decode("utf-8", "replace").splitlines():
        v = line.split("|", 5)
        if len(v) == 6 and v[0] and all(c.isalnum() or c in "-_" for c in v[0]):
            out.append({"name": v[0], "since": int(v[1] or 0), "attached": v[2] != "0", "pid": int(v[3] or 0), "command": v[4], "cwd": v[5]})
    return {"terms": out}


OPS = {
    "hello": op_hello, "list": op_list, "stat": op_stat, "read": op_read, "write": op_write,
    "complete": op_complete, "procs": op_procs, "kill": op_kill, "sys": op_sys, "grep": op_grep, "grep_stop": op_grep_stop,
    "tree": op_tree, "cwd": op_cwd, "walk": op_walk, "rchunk": op_rchunk, "wchunk": op_wchunk,
    "finish": op_finish, "mkdirs": op_mkdirs, "serial_ports": op_serial_ports,
    "mkdir": op_mkdir, "create": op_create, "rename": op_rename, "delete": op_delete,
    "git": op_git, "lsp_start": op_lsp_start, "lsp_stop": op_lsp_stop,
    "lsp_root": op_lsp_root, "lines": op_lines,
    "term_open": op_term_open, "term_close": op_term_close, "term_list": op_term_list,
}


def handle(req):
    rid = req.get("id")
    try:
        fn = OPS.get(req.get("op"))
        if fn is None:
            raise ValueError("unknown op %r" % req.get("op"))
        res = fn(req)
        res["id"], res["ok"] = rid, True
        send(res)
    except Exception as exc:
        send({"id": rid, "ok": False, "error": "%s: %s" % (type(exc).__name__, exc)})


def main():
    send({"id": 0, "ok": True, "event": "ready", **op_hello({})})
    for raw in sys.stdin.buffer:
        line = raw.strip()
        if not line:
            continue
        try:
            req = json.loads(line.decode("utf-8", "replace"))
        except ValueError as exc:
            send({"id": None, "ok": False, "error": "bad json: %s" % exc})
            continue
        if isinstance(req, dict) and req.get("op") == "lsp_send":
            lsp_send(req)
            continue
        if isinstance(req, dict) and req.get("op") == "term_send":
            term_send(req)
            continue
        threading.Thread(target=handle, args=(req,), daemon=True).start()
    lsp_stop_all()


main()
