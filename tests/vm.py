# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Drive a Debian 13 VM in QEMU over its serial console.

The VM boots the official Debian cloud image
("nocloud": root without password on the console) with -snapshot, so the
image file itself never changes. Files go in on a second, read-only ext4
disk built with mke2fs -d (no root needed).
"""

from __future__ import annotations

import os
import re
import shutil
import socket
import subprocess
import tempfile
import threading
import time


PASSWORD = "sputnik-test"


def find(tool: str) -> str:
    # mke2fs lives in /usr/sbin, outside a normal user's PATH.
    path = shutil.which(tool) or shutil.which(tool, path="/usr/sbin:/sbin")
    if not path:
        raise SystemExit(f"vm: {tool} not found")
    return path


def ext4_image(src_dir: str, path: str, size_mb: int = 256) -> None:
    subprocess.run(
        [find("mke2fs"), "-q", "-t", "ext4", "-L", "SPUTNIKTEST", "-d", src_dir, "-F", path, f"{size_mb}M"],
        check=True,
        capture_output=True,
    )


def ovmf() -> tuple[str, str]:
    roots = [os.environ.get("SPUTNIK_OVMF_DIR", "")] + [
        os.path.join(d, "..", "OVMF") for d in os.environ.get("QEMU_DATADIRS", "").split(":") if d
    ] + ["/usr/share/OVMF"]
    for r in roots:
        if not r:
            continue
        for c, v in (("OVMF_CODE_4M.fd", "OVMF_VARS_4M.fd"), ("OVMF_CODE.fd", "OVMF_VARS.fd")):
            if os.path.isfile(os.path.join(r, c)) and os.path.isfile(os.path.join(r, v)):
                return os.path.join(r, c), os.path.join(r, v)
    raise SystemExit("vm: OVMF not found")


class VM:
    def __init__(self, image: str, data_dir: str | None = None, uefi: bool = True, mem: int = 2048,
                 scratch_gb: int = 0):
        self.work = tempfile.mkdtemp(prefix="pinkpkg-vm-")
        self.mon = os.path.join(self.work, "mon.sock")
        self.ser = os.path.join(self.work, "ser.sock")
        self.log = open(os.path.join(self.work, "serial.log"), "wb")
        args = [
            find("qemu-system-x86_64"), "-m", str(mem), "-smp", "2", "-display", "none",
            "-machine", "q35", "-device", "VGA,vgamem_mb=64",
            "-drive", f"file={image},if=virtio,format=qcow2,snapshot=on",
            "-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0",
            "-monitor", f"unix:{self.mon},server,nowait",
            "-serial", f"unix:{self.ser},server,nowait",
        ]
        if data_dir:
            img = os.path.join(self.work, "data.img")
            ext4_image(data_dir, img)
            args += ["-drive", f"file={img},if=virtio,format=raw,readonly=on"]
        if scratch_gb:
            # An empty sparse disk (/dev/vdc) for builds that need room.
            img = os.path.join(self.work, "scratch.img")
            with open(img, "wb") as f:
                f.truncate(scratch_gb << 30)
            args += ["-drive", f"file={img},if=virtio,format=raw"]
        if uefi:
            code, vars_ = ovmf()
            vcopy = os.path.join(self.work, "vars.fd")
            shutil.copyfile(vars_, vcopy)
            args += ["-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={vcopy}"]
        for d in os.environ.get("QEMU_DATADIRS", "").split(":"):
            if d:
                args += ["-L", d]
        if os.access("/dev/kvm", os.R_OK | os.W_OK):
            args += ["-enable-kvm", "-cpu", "host"]
        self.proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=open(os.path.join(self.work, "qemu.err"), "wb"))
        self.sock = self._connect(self.ser)
        self.buf = b""
        self._start_reader()

    def _start_reader(self) -> None:
        # The serial console is read all the time, also while the test only
        # takes screenshots: an unread console fills up, and then systemd
        # waits about 30 s on every status line it writes to it.
        self._incoming: list[bytes] = []
        self._cond = threading.Condition()
        self._closed = False

        def reader() -> None:
            while not self._closed:
                try:
                    d = self.sock.recv(65536)
                except OSError:
                    break
                if not d:
                    break
                self.log.write(d)
                self.log.flush()
                with self._cond:
                    self._incoming.append(d)
                    self._cond.notify_all()

        self._reader = threading.Thread(target=reader, daemon=True)
        self._reader.start()

    def _connect(self, path: str) -> socket.socket:
        for _ in range(200):
            try:
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.connect(path)
                return s
            except OSError:
                time.sleep(0.05)
        raise RuntimeError(f"cannot connect {path}")

    def _pump(self, timeout: float) -> None:
        with self._cond:
            if not self._incoming:
                self._cond.wait(timeout)
            data, self._incoming = b"".join(self._incoming), []
        self.buf += data

    def expect(self, pattern: str | bytes, timeout: float = 120.0) -> re.Match:
        pat = re.compile(pattern.encode() if isinstance(pattern, str) else pattern)
        end = time.time() + timeout
        while time.time() < end:
            m = pat.search(self.buf)
            if m:
                self.buf = self.buf[m.end():]
                return m
            if self.proc.poll() is not None:
                raise RuntimeError("QEMU exited")
            self._pump(0.5)
        tail = self.buf[-600:].decode(errors="replace")
        raise TimeoutError(f"timeout waiting for {pattern!r}; last output:\n{tail}")

    def send(self, text: str) -> None:
        self.sock.sendall(text.encode())

    def login(self, timeout: float = 900.0) -> None:
        # The first boot of the cloud image runs systemd-firstboot, which
        # asks for keymap, locale and so on: Enter keeps the defaults.
        end = time.time() + timeout
        quiet_since = time.time()
        size = len(self.buf)
        handled = 0
        while True:
            if re.search(rb"login: $", self.buf.rstrip(b" ") + b" ") or re.search(rb"login: ", self.buf[-200:]):
                break
            if time.time() > end:
                raise TimeoutError("no login prompt; last output:\n" + self.buf[-600:].decode(errors="replace"))
            if self.proc.poll() is not None:
                raise RuntimeError("QEMU exited")
            self._pump(1.0)
            if len(self.buf) != size:
                size = len(self.buf)
                quiet_since = time.time()
            if re.search(rb"root password[^\n]*: ", self.buf[handled:]):
                # Debian 13 locks root until firstboot sets a password. The
                # VM runs from a snapshot, so a fixed one does no harm.
                handled = len(self.buf)
                self.send(PASSWORD + "\r")
                quiet_since = time.time()
            elif time.time() - quiet_since > 40:
                self.send("\r")
                quiet_since = time.time()
        self.buf = b""
        self.send("root\n")
        m = self.expect(r"(Password: |root@[^:]*:[^#]*# )", 60)
        if m.group(1) == b"Password: ":
            self.send(PASSWORD + "\n")
            self.expect(r"root@[^:]*:[^#]*# ", 60)
        # A marker prompt makes command output easy to cut out.
        self.send("export PS1='SPUTNIK-PROMPT# '; stty -echo; export TERM=dumb\n")
        self.expect(r"SPUTNIK-PROMPT# ", 30)

    def run(self, cmd: str, timeout: float = 300.0) -> tuple[int, str]:
        self.buf = b""
        self.send(f"{cmd}; echo \"SPUTNIK-RC=$?\"\n")
        m = self.expect(r"SPUTNIK-RC=(\d+)\r?\n", timeout)
        out = self.buf_before(m)
        self.expect(r"SPUTNIK-PROMPT# ", 30)
        return int(m.group(1)), out

    def buf_before(self, m: re.Match) -> str:
        return m.string[: m.start()].decode(errors="replace").replace("\r", "")

    def monitor(self, command: str) -> None:
        s = self._connect(self.mon)
        s.settimeout(10)
        s.recv(4096)
        s.sendall((command + "\n").encode())
        time.sleep(0.2)
        try:
            s.recv(65536)
        except socket.timeout:
            pass
        s.close()

    def screendump(self, path: str) -> None:
        tmp = path + ".ppm"
        if os.path.exists(tmp):
            os.remove(tmp)
        self.monitor(f"screendump {tmp}")
        for _ in range(100):
            if os.path.exists(tmp) and os.path.getsize(tmp) > 0:
                time.sleep(0.2)
                break
            time.sleep(0.1)
        os.replace(tmp, path)

    def key(self, name: str) -> None:
        self.monitor(f"sendkey {name}")

    def close(self) -> None:
        self._closed = True
        try:
            self.monitor("quit")
        except Exception:
            pass
        try:
            self.proc.wait(10)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        self._reader.join(5)
        self.log.close()
