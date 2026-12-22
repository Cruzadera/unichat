#!/usr/bin/env python3
"""RSS, PSS and idle CPU of UniChat, its backend and the reference apps (Linux).

Start what is to be measured, leave it idle for two minutes and run this.
"""
import os, time, statistics as st
def procs():
    out={}
    for p in os.listdir('/proc'):
        if not p.isdigit(): continue
        try:
            stat=open(f'/proc/{p}/stat').read(); ppid=int(stat.rsplit(')',1)[1].split()[1])
            cmd=open(f'/proc/{p}/cmdline','rb').read().split(b'\0')
            f=stat.rsplit(')',1)[1].split(); out[int(p)]=(ppid,[c.decode(errors='replace') for c in cmd if c],int(f[11])+int(f[12]))
        except OSError: pass
    return out
def tree(ps,roots):
    s=set(roots)
    while True:
        more={p for p,v in ps.items() if v[0] in s}-s
        if not more: return s
        s|=more
def mem(pids):
    r=ps_=0
    for p in pids:
        try:
            for l in open(f'/proc/{p}/smaps_rollup'):
                if l.startswith('Rss:'): r+=int(l.split()[1])
                if l.startswith('Pss:'): ps_+=int(l.split()[1])
        except OSError: pass
    return r/1024,ps_/1024
def groups(ps):
    base=lambda v: os.path.basename(v[1][0]) if v[1] else ''
    g={}
    g['UniChat']=tree(ps,[p for p,v in ps.items() if base(v)=='unichat'])
    g['backend']=tree(ps,[p for p,v in ps.items() if base(v)=='tuimessenger' and '-data' in v[1]])
    g['TuiMessenger TUI']=tree(ps,[p for p,v in ps.items() if base(v)=='tuimessenger' and v[1][1:2]==['tui']])
    g['its terminal']={p for p,v in ps.items() if base(v)=='tuimessenger-konsole'}
    g['ZapFast']=tree(ps,[p for p,v in ps.items() if base(v)=='zapfast'])
    return g
samples={}; first=procs(); t0=time.time()
for i in range(5):
    ps=procs()
    for n,pids in groups(ps).items(): samples.setdefault(n,[]).append((len(pids),*mem(pids)))
    time.sleep(12)
ps=procs(); dt=time.time()-t0; hz=os.sysconf('SC_CLK_TCK')
for n,v in samples.items():
    cpu=sum((ps[p][2]-first[p][2]) for p in groups(ps)[n] if p in first and p in ps)/hz/dt*100
    print(f"{n}: procs {v[-1][0]} RSS {st.median(x[1] for x in v):.0f} PSS {st.median(x[2] for x in v):.0f} CPU {cpu:.1f}%")
