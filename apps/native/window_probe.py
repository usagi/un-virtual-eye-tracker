"""Windows development test. Create a private desktop. Only post messages to the owned hidden desktop window."""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import os, socket, subprocess, sys, tempfile, time

U, K = c.WinDLL("user32",use_last_error=True), c.WinDLL("kernel32",use_last_error=True)
H, D, S = w.HANDLE, w.DWORD, w.LPWSTR
class Startup(c.Structure):
    _fields_ = [('cb',D),('reserved',S),('desktop',S),('title',S),('coords',D*8),
                ('show',w.WORD),('size',w.WORD),('bytes',H),('handles',H*3)]
class Child(c.Structure):
    _fields_ = [('process',H),('thread',H),('pid',D),('tid',D)]

def api(fn, result, *args):
    fn.argtypes, fn.restype = args, result
    return fn

if "--edit" in sys.argv:
    assert api(U.SetProcessDpiAwarenessContext,w.BOOL,H)(-4)
create = api(U.CreateDesktopW,H,S,S,H,D,D,H)
launch = api(K.CreateProcessW,w.BOOL,S,S,H,H,w.BOOL,D,H,S,c.POINTER(Startup),c.POINTER(Child))
close = api(K.CloseHandle,w.BOOL,H)
wait = api(K.WaitForSingleObject,D,H,D)
callback = c.WINFUNCTYPE(w.BOOL,H,w.LPARAM)
enum = api(U.EnumDesktopWindows,w.BOOL,H,callback,w.LPARAM)
owner = api(U.GetWindowThreadProcessId,D,H,c.POINTER(D))
title = api(U.GetWindowTextW,c.c_int,H,S,c.c_int)
post = api(U.PostMessageW,w.BOOL,H,D,w.WPARAM,w.LPARAM)
name = f"unvet-check-{os.getpid()}"
exe = Path(sys.argv[1]).resolve(strict=True)
assert exe.name == 'unvet.exe' and exe.parent.name == 'debug'
desk = create(name,None,None,0,0x1ff,None)
if not desk:
    raise c.WinError(c.get_last_error())

def run(path, addr, edit=False):
    pi, si = Child(), Startup()
    si.cb, si.desktop = c.sizeof(si), name
    cmd = c.create_unicode_buffer(subprocess.list2cmdline([str(exe),'--probe-edit' if edit else '--probe-vmc',str(path)]))
    if not launch(str(exe),cmd,None,None,False,0x08000000,None,None,c.byref(si),c.byref(pi)):
        raise c.WinError(c.get_last_error())
    close(pi.thread)
    found = []
    @callback
    def visit(hwnd,_):
        pid, buf = D(), c.create_unicode_buffer(128)
        owner(hwnd,c.byref(pid))
        if pid.value == pi.pid and title(hwnd,buf,128) and buf.value=='UNVET / isolated VMC':
            found.append(hwnd)
        return True
    try:
        for _ in range(250):
            if wait(pi.process,40)==0:
                raise RuntimeError('early exit')
            enum(desk,visit,0)
            if found:
                break
        assert found
        time.sleep(.65)
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
            try:
                sock.bind(addr)
            except OSError as err:
                assert err.winerror==10048
            else:
                raise RuntimeError('receiver missing')
        # Even a regressed duplicate must stay on the private desktop.
        other=Child()
        cmd=c.create_unicode_buffer(subprocess.list2cmdline([str(exe),'--probe-edit' if edit else '--probe-vmc',str(path)]))
        if not launch(str(exe),cmd,None,None,False,0x08000000,None,None,c.byref(si),c.byref(other)):
            raise c.WinError(c.get_last_error())
        close(other.thread)
        try:
            assert wait(other.process,5000)==0
            status=D()
            assert api(K.GetExitCodeProcess,w.BOOL,H,c.POINTER(D))(other.process,c.byref(status)) and status.value==1
        finally:
            if wait(other.process,0)!=0:
                api(K.TerminateProcess,w.BOOL,H,D)(other.process,1)
                wait(other.process,3000)
            close(other.process)
        if edit:
            import tomllib
            hwnd=found[0]
            scale=api(U.GetDpiForWindow,D,H)(hwnd)/96
            def mouse(msg,x,y,held=0):
                assert post(hwnd,msg,held,(round(y*scale)<<16)|round(x*scale))

            def click(x,y):
                mouse(0x200,x,y)
                mouse(0x201,x,y,1)
                mouse(0x202,x,y)
                time.sleep(.25)
            click(259,105)
            click(392,136)
            for msg,lp in [(0x100,0x420001),(0x101,0xc0420001)]:
                assert post(hwnd,msg,0x77,lp)  # F8 on the isolated editor only
            time.sleep(.25)
            click(780,231)
            click(833,582)
            click(900,105)
            mouse(0x200,709,343)
            mouse(0x201,709,343,1)
            mouse(0x200,783,343,1)
            mouse(0x202,783,343)
            for msg,lp in [(0x100,0x14d0001),(0x101,0xc14d0001)]:
                assert post(hwnd,msg,0x27,lp)
            time.sleep(.2)
            click(900,580)
            for _ in range(40):
                content=tomllib.loads(path.read_text())
                if 'mapping' in content:break
                time.sleep(.1)
            value=content['mapping']['independent_blend']['driving']['sensitivity']
            print('drag 100 -> 130, arrow right ->',value)
            assert abs(value-1.31)<0.001
            assert content["runtime"]["hotkey_recalibrate"]=="F8",content["runtime"]
            assert content["runtime"]["clutch_hotkey_mode"]=="press_on_release_off"
            print("F8 recorded, hold mode selected and saved")
        start=time.monotonic()
        if not post(found[0],0x10,0,0):
            raise c.WinError(c.get_last_error())
        assert wait(pi.process,5000)==0
        code=D()
        assert api(K.GetExitCodeProcess,w.BOOL,H,c.POINTER(D))(pi.process,c.byref(code)) and not code.value
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
            sock.bind(addr)
        print(pi.pid, 'duplicate rejected, WM_CLOSE exit 0, UDP released',round((time.monotonic()-start)*1000,1),'ms')
    finally:
        if wait(pi.process,0)!=0:
            api(K.TerminateProcess,w.BOOL,H,D)(pi.process,1)
            wait(pi.process,3000)
        close(pi.process)

try:
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind(('127.0.0.1',0))
        addr=sock.getsockname()
    with tempfile.TemporaryDirectory(dir=Path('target/review/output/p2')) as d:
        path=Path(d).resolve()/'probe.toml'
        data=f'config_version=2\n[input]\nsource="vmc_osc"\nvmc_osc_port={addr[1]}\n'.encode()
        path.write_bytes(data)
        for _ in range(3):
            run(path,addr)
            assert path.read_bytes()==data
        if "--edit" in sys.argv: run(path,addr,True)
finally:
    api(U.CloseDesktop,w.BOOL,H)(desk)
