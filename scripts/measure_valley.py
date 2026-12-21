import os,ctypes as c,subprocess as sp,sys,time
from ctypes import wintypes as w
import tempfile
for var, sub in [('APPDATA','isolated'), ('LOCALAPPDATA','local')]:
 path=os.path.abspath(os.path.join('target',sub))
 os.makedirs(path,exist_ok=True)
 os.environ[var]=tempfile.mkdtemp(prefix='input-',dir=path) if len(sys.argv)>2 and 'guard_input' in sys.argv[2] else path
os.environ['RUST_MIN_STACK']='67108864'
k=c.WinDLL('kernel32',use_last_error=True)
ps=c.WinDLL('psapi')
u=c.WinDLL('user32')
k.CreateJobObjectW.restype=w.HANDLE
u.CreateDesktopW.restype=w.HANDLE
class Counters(c.Structure):
 _fields_=[("cb",w.DWORD),("faults",w.DWORD)]+[(f'k{i}',c.c_size_t) for i in range(8)]
def metrics(handle):
 data=Counters()
 assert ps.GetProcessMemoryInfo(w.HANDLE(handle),c.byref(data),c.sizeof(data))
 print('peak_working_set_bytes',data.k0,'peak_pagefile_bytes',data.k7,flush=True)
if sys.argv[1] in ('server','full'):
 job=w.HANDLE(k.CreateJobObjectW(None,None))
 data=c.create_string_buffer(144)
 c.c_uint32.from_buffer(data,16).value=0x2100
 c.c_uint64.from_buffer(data,112).value=1<<30
 assert k.SetInformationJobObject(job,9,data,144),c.get_last_error()
 env=dict(os.environ,GRASS_DEDICATED_PORT='45719',LANTERN_TICK_METRICS='1')
 p=sp.Popen(['target/release/lantern-server.exe','--loopback','--port','45719'],stdout=open("target/tick.log","w"),stderr=sp.STDOUT,env=env,creationflags=sp.CREATE_NO_WINDOW)
 try:
  assert k.AssignProcessToJobObject(job,w.HANDLE(int(p._handle))),c.get_last_error()
  print('Windows Job process memory limit',1<<30,flush=True)
  time.sleep(.35)
  assert p.poll() is None
  test=os.path.abspath(sys.argv[2]);assert os.path.isfile(test) and (os.path.basename(test).startswith('lantern_below-') or os.path.basename(test)=='load23.exe')
  r=sp.run(([test,'45719'] if sys.argv[1]=='full' else [test,'grass_loopback','--nocapture']),env=env,timeout=50)
  metrics(int(p._handle))
  sys.exit(r.returncode)
 finally:
  p.terminate();p.wait()
else:
 class Startup(c.Structure):
  _fields_=[('cb',w.DWORD),('reserved',w.LPWSTR),('desktop',w.LPWSTR),('title',w.LPWSTR),('dwords',w.DWORD*8),('show',w.WORD),('count',w.WORD),('ptr',c.c_void_p),('handles',w.HANDLE*3)]
 class Proc(c.Structure):
  _fields_=[('process',w.HANDLE),('thread',w.HANDLE),('pid',w.DWORD),('tid',w.DWORD)]
 desktop='LanternReview'+str(os.getpid())
 desk=u.CreateDesktopW(desktop,None,None,0,0x1ff,None)
 assert desk,c.get_last_error()
 si=Startup();si.cb=c.sizeof(si);si.desktop=desktop
 # Capture backend diagnostics without attaching the child to any visible console.
 import msvcrt
 output=tempfile.TemporaryFile()
 null=open(os.devnull,"rb")
 si.dwords[7]=0x100 # STARTF_USESTDHANDLES
 si.handles[0]=msvcrt.get_osfhandle(null.fileno())
 si.handles[1]=si.handles[2]=msvcrt.get_osfhandle(output.fileno())
 for handle in si.handles: os.set_handle_inheritable(handle,True)
 proc=Proc()
 cmd=c.create_unicode_buffer(sp.list2cmdline(sys.argv[2:]))
 assert k.CreateProcessW(None,cmd,None,None,True,sp.CREATE_NO_WINDOW,None,None,c.byref(si),c.byref(proc)),c.get_last_error()
 h=w.HANDLE(proc.process)
 if sys.argv[1]=='trend':
  # Keep the reviewed process below normal priority. Never attach to a user window.
  k.SetPriorityClass(h,0x4000)
  start=time.monotonic()
  from pathlib import Path
  folder=Path(sys.argv[3])
  print("elapsed_ms,working_set_bytes,commit_bytes,last_output",flush=True)
  while k.WaitForSingleObject(h,200)==258:
   data=Counters()
   if not ps.GetProcessMemoryInfo(h,c.byref(data),c.sizeof(data)): break
   elapsed=time.monotonic()-start
   latest=max(folder.iterdir(),key=lambda f:f.stat().st_mtime_ns,default=None)
   print(round(elapsed*1000),data.k1,data.k6,latest.name if latest else '-',sep=',',flush=True)
   if elapsed>180 or data.k6>1024**3:
    k.TerminateProcess(h,100)
    k.WaitForSingleObject(h,3000)
    break
 elif k.WaitForSingleObject(h,120000)!=0:k.TerminateProcess(h,100)
 output.seek(0)
 print(output.read().decode("utf-8",errors="replace"),flush=True)
 metrics(proc.process)
 code=w.DWORD()
 k.GetExitCodeProcess(h,c.byref(code))
 print('render exit',code.value)
 sys.exit(code.value)
