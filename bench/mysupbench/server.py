"""One server instance: its directory, its config, its cgroup, its lifetime.

The harness never touches a system service. Each arm gets a directory of
its own with a data directory, a config file naming every setting that is
not the server's default, and a socket.
"""

import os
import re
import shutil
import subprocess
import time

CG_ROOT = "/sys/fs/cgroup/memory"


INNODB_LOG = "ib_logfile0"

# In a my.cnf, before what the run alone sets.
RUNNING = "# This run's own:\n"


class MemCgroup:
    """A cgroup v1 memory group holding the server and nothing else.

    Every run uses one, limited or not, because its peak is how the
    server's memory is recorded.
    """

    def __init__(self, name):
        if not os.path.exists(os.path.join(CG_ROOT, "memory.limit_in_bytes")):
            raise RuntimeError(
                f"no cgroup v1 memory controller at {CG_ROOT}; the memory "
                "limit and the peak are taken from it")
        self.path = os.path.join(CG_ROOT, "mysup-bench-" + name)

    def _write(self, name, value):
        with open(os.path.join(self.path, name), "w") as f:
            f.write(str(value))

    def _read(self, name):
        with open(os.path.join(self.path, name)) as f:
            return f.read()

    def create(self, limit=None):
        self.destroy()
        os.makedirs(self.path)
        if limit:
            self._write("memory.limit_in_bytes", limit)
            if os.path.exists(
                    os.path.join(self.path, "memory.memsw.limit_in_bytes")):
                self._write("memory.memsw.limit_in_bytes", limit)

    def _swap(self):
        """The limit on memory and swap together, where the kernel has one."""
        try:
            limit = int(self._read("memory.memsw.limit_in_bytes"))
        except FileNotFoundError:
            return None
        return limit if limit < (1 << 60) else None

    def destroy(self):
        if not os.path.isdir(self.path):
            return
        err = None
        for _ in range(100):
            try:
                os.rmdir(self.path)
                return
            except OSError as e:
                err = e
                time.sleep(0.1)
        raise err

    def enter(self):
        self._write("cgroup.procs", os.getpid())

    def reset_peak(self):
        self._write("memory.max_usage_in_bytes", 0)

    def read(self):
        stat = dict(l.split() for l in self._read("memory.stat").splitlines())
        oom = dict(
            l.split() for l in self._read("memory.oom_control").splitlines())
        limit = int(self._read("memory.limit_in_bytes"))
        return {
            "limit": limit if limit < (1 << 60) else None,
            "swap": self._swap(),
            "usage": int(self._read("memory.usage_in_bytes")),
            "peak": int(self._read("memory.max_usage_in_bytes")),
            "failcnt": int(self._read("memory.failcnt")),
            "rss": int(stat["rss"]),
            "cache": int(stat["cache"]),
            "oom_kill": int(oom.get("oom_kill", 0)),
        }


class Flavor:
    """A server installation: where its executables are and which family
    it belongs to.

    `root` None is the distribution's MariaDB on PATH. Otherwise it is a
    directory holding a server's packages unpacked (`dpkg-deb -x`), which
    is how a second server lives beside the first: MariaDB's and MySQL's
    packages cannot both be installed.
    """

    def __init__(self, root=None):
        self.root = os.path.abspath(root) if root else None
        self.mysqld = self._find("mariadbd", "mysqld")
        self.kind = ("mariadb" if os.path.basename(self.mysqld) == "mariadbd"
                     else "mysql")
        self.client = self._find("mariadb", "mysql")
        self.admin = self._find("mariadb-admin", "mysqladmin")
        self.install_db = (self._find("mariadb-install-db")
                           if self.kind == "mariadb" else None)
        self.group = "mariadbd" if self.kind == "mariadb" else "mysqld"

    def _find(self, *names):
        for name in names:
            if self.root is None:
                path = shutil.which(name)
                if path:
                    return path
                continue
            for d in ("usr/sbin", "usr/bin", "sbin", "bin", "scripts"):
                path = os.path.join(self.root, d, name)
                if os.path.exists(path):
                    return path
        raise RuntimeError(
            f"none of {names} found "
            f"{'under ' + self.root if self.root else 'on PATH'}; "
            "see bench/README.md")

    def env(self):
        """The environment for its executables: an unpacked server finds
        its own shared libraries first."""
        env = dict(os.environ)
        if self.root:
            libs = [os.path.join(self.root, d) for d in (
                "usr/lib/x86_64-linux-gnu", "usr/lib/mysql/private",
                "usr/lib/private", "usr/lib")]
            env["LD_LIBRARY_PATH"] = ":".join(
                [d for d in libs if os.path.isdir(d)]
                + [env.get("LD_LIBRARY_PATH", "")]).strip(":")
        return env

    def settings(self):
        """What an unpacked server must be told about where it lives."""
        if not self.root:
            return []
        usr = os.path.join(self.root, "usr")
        return [("basedir", usr),
                ("plugin_dir", os.path.join(usr, "lib/mysql/plugin"))]

    def version(self):
        out = subprocess.run([self.mysqld, "--no-defaults", "--version"],
                             capture_output=True, text=True, check=True,
                             env=self.env()).stdout
        return out.strip()

    def tag(self):
        """A short name for directories and tables: family and version."""
        text = self.version()
        m = re.search(r"Ver (\d+\.\d+\.\d+)", text)
        family = ("percona" if "Percona" in text else self.kind)
        return f"{family}-{m.group(1)}" if m else family


class ServerDied(RuntimeError):
    pass


class Instance:
    def __init__(self, flavor, directory, name, preload=None):
        """`preload` is a shared library the server is started under, by
        soname: how an arm runs with an allocator other than the C
        library's."""
        self.flavor = flavor
        self.name = name
        self.preload = preload
        self.dir = directory
        self.datadir = os.path.join(directory, "data")
        self.snapdir = os.path.join(directory, "snapshot")
        self.tmpdir = os.path.join(directory, "tmp")
        self.sock = os.path.join(directory, "mysqld.sock")
        self.cnf = os.path.join(directory, "my.cnf")
        self.errlog = os.path.join(directory, "error.log")
        self.proc = None
        self.cgroup = MemCgroup(name)

    # -- config ---------------------------------------------------------

    def write_cnf(self, settings, running=()):
        """Lists of (name, value); value None is a flag. `running` is what
        the run alone sets: a table loaded without it is the same table."""
        fixed = [
            ("datadir", self.datadir),
            ("socket", self.sock),
            ("pid-file", os.path.join(self.dir, "mysqld.pid")),
            ("log-error", self.errlog),
            ("tmpdir", self.tmpdir),
        ]
        if os.geteuid() == 0:
            fixed.append(("user", "root"))
        if self.flavor.kind == "mysql":
            # Its compiled-in default is a directory under /var/lib that
            # only its package creates, and it will not start without one.
            fixed.append(("secure-file-priv", self.tmpdir))
        os.makedirs(self.tmpdir, exist_ok=True)
        with open(self.cnf, "w") as f:
            f.write(f"[{self.flavor.group}]\n")
            for k, v in fixed + self.flavor.settings() + list(settings):
                f.write(k + "\n" if v is None else f"{k}={v}\n")
            f.write(RUNNING)
            for k, v in running:
                f.write(f"{k}={v}\n")

    def cnf_text(self):
        with open(self.cnf) as f:
            return f.read()

    def table_cnf(self):
        """The settings a table is loaded with."""
        return self.cnf_text().split(RUNNING)[0]

    # -- lifetime -------------------------------------------------------

    def init(self):
        if os.path.exists(self.datadir):
            shutil.rmtree(self.datadir)
        fl = self.flavor
        if fl.kind == "mariadb":
            cmd = [fl.install_db, "--no-defaults",
                   "--datadir=" + self.datadir,
                   "--auth-root-authentication-method=normal"]
            if fl.root:
                cmd.append("--basedir=" + os.path.join(fl.root, "usr"))
        else:
            # root@localhost with an empty password, as MariaDB's
            # `normal` method leaves it.
            cmd = [fl.mysqld, "--no-defaults", "--initialize-insecure",
                   "--datadir=" + self.datadir] + [
                       f"--{k}={v}" for k, v in fl.settings()]
        if os.geteuid() == 0:
            cmd.append("--user=root")
        r = subprocess.run(cmd, capture_output=True, text=True, env=fl.env())
        if r.returncode != 0:
            raise RuntimeError("initialising the data directory failed:\n"
                               + r.stdout + r.stderr)

    def start(self, limit=None):
        assert self.proc is None
        self.cgroup.create(limit)
        if os.path.exists(self.sock):
            os.unlink(self.sock)
        log = open(os.path.join(self.dir, "stdout.log"), "ab")
        env = self.flavor.env()
        if self.preload:
            env["LD_PRELOAD"] = self.preload
        self.proc = subprocess.Popen(
            [self.flavor.mysqld, "--defaults-file=" + self.cnf],
            stdout=log, stderr=log, stdin=subprocess.DEVNULL,
            preexec_fn=self.cgroup.enter, env=env)
        log.close()
        deadline = time.monotonic() + 600
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                self._died("exited during startup")
            if os.path.exists(self.sock):
                r = subprocess.run(self._client() + ["-e", "select 1"],
                                   capture_output=True, text=True,
                                   env=self.flavor.env())
                if r.returncode == 0:
                    return
            time.sleep(0.2)
        self._died("did not accept connections within 600 s")

    def _died(self, what):
        tail = ""
        if os.path.exists(self.errlog):
            with open(self.errlog, errors="replace") as f:
                tail = "".join(f.readlines()[-25:])
        code = self.proc.poll() if self.proc else None
        self.proc = None
        raise ServerDied(f"{self.name}: server {what} (exit {code})\n{tail}")

    def check(self):
        """Raise if the server is gone, saying whether the cgroup killed it."""
        if self.proc is not None and self.proc.poll() is not None:
            self._gone("died")

    def _gone(self, what):
        cg = self.cgroup.read()
        self._died(f"{what}; cgroup oom_kill={cg['oom_kill']} "
                   f"failcnt={cg['failcnt']}")

    @property
    def pid(self):
        return self.proc.pid

    def preloaded(self):
        """Whether the running server has its preload mapped. The dynamic
        loader only warns when it cannot find one."""
        if not self.preload:
            return True
        with open(f"/proc/{self.pid}/maps") as f:
            return any(os.path.basename(line.split()[-1]).startswith(
                self.preload) for line in f if "/" in line)

    def stop(self, slow=False):
        """Shut down, and raise if the server dies of it. `slow` asks InnoDB
        for a full purge and merge first, so the files left behind hold no
        deferred work."""
        if self.proc is None:
            return
        if self.proc.poll() is None:
            if slow:
                self.sql("SET GLOBAL innodb_fast_shutdown=0")
            # The client waits for the server's pid file to go, an hour at the
            # most. One that is killed while it shuts down leaves it there.
            client = subprocess.Popen(
                [self.flavor.admin, "--no-defaults", "-S", self.sock,
                 "-uroot", "shutdown"], stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                env=self.flavor.env())
            try:
                self.proc.wait(timeout=1800)
            finally:
                client.kill()
                client.wait()
        if self.proc.returncode != 0:
            self._gone("died while it shut down")
        self.proc = None

    def kill(self):
        if self.proc is not None and self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait()
        self.proc = None

    # -- SQL ------------------------------------------------------------

    def _client(self, db=None):
        cmd = [self.flavor.client, "--no-defaults", "-S", self.sock,
               "-uroot", "-B", "-N", "--raw"]
        if db:
            cmd.append(db)
        return cmd

    def sql(self, query, db=None):
        r = subprocess.run(self._client(db) + ["-e", query],
                           capture_output=True, text=True,
                           env=self.flavor.env())
        if r.returncode != 0:
            self.check()
            raise RuntimeError(f"{self.name}: {query!r} failed: {r.stderr}")
        return [line.split("\t") for line in r.stdout.splitlines()]

    def script(self, text, db=None):
        """Send many statements through one client; what it printed."""
        r = subprocess.run(self._client(db), input=text,
                           capture_output=True, text=True,
                           env=self.flavor.env())
        if r.returncode != 0:
            self.check()
            raise RuntimeError(f"{self.name}: a script failed: "
                               f"{r.stderr[-500:]}")
        return r.stdout

    def sql_text(self, query, db=None):
        cmd = self._client(db)
        cmd.remove("-N")
        r = subprocess.run(cmd + ["-e", query], capture_output=True,
                           text=True, env=self.flavor.env())
        if r.returncode != 0:
            self.check()
            raise RuntimeError(f"{self.name}: {query!r} failed: {r.stderr}")
        return r.stdout

    # -- files ----------------------------------------------------------

    def snapshot(self):
        """Keep the stopped server's data directory as loaded."""
        assert self.proc is None
        if os.path.exists(self.snapdir):
            shutil.rmtree(self.snapdir)
        subprocess.run(["cp", "-a", self.datadir, self.snapdir], check=True)

    def restore(self):
        assert self.proc is None
        if os.path.exists(self.datadir):
            shutil.rmtree(self.datadir)
        subprocess.run(["cp", "-a", self.snapdir, self.datadir], check=True)

    def discard(self):
        """Removes the data directory, which is a copy of the snapshot and
        what a cell has written to it since."""
        assert self.proc is None and self.has_snapshot()
        shutil.rmtree(self.datadir, ignore_errors=True)

    def innodb_log_size(self):
        try:
            return os.stat(os.path.join(self.datadir, INNODB_LOG)).st_size
        except FileNotFoundError:
            return None

    def write_innodb_log(self):
        """Writes InnoDB's log over with its own bytes. InnoDB reserves the
        blocks of a log it makes and writes none of them, and the file
        system has more to do at the sync after the first write to each: a
        cost of the first pass through a new log, and of no later one."""
        assert self.proc is None
        with open(os.path.join(self.datadir, INNODB_LOG), "r+b",
                  buffering=0) as f:
            at = 0
            while block := f.read(4 << 20):
                f.seek(at)
                f.write(block)
                at += len(block)
            os.fsync(f.fileno())

    def has_snapshot(self):
        return os.path.isdir(self.snapdir)


def tree_bytes(root, keep=lambda rel: True):
    """Bytes allocated to the files under `root` that `keep` accepts."""
    total = 0
    for base, _dirs, files in os.walk(root):
        for name in files:
            path = os.path.join(base, name)
            if keep(os.path.relpath(path, root)):
                total += os.lstat(path).st_blocks * 512
    return total


def drop_page_cache():
    subprocess.run(["sync"], check=True)
    with open("/proc/sys/vm/drop_caches", "w") as f:
        f.write("3\n")
