#!/usr/bin/env python3
"""pomiar-ram.py <pid> [sekundy]: RAM (PSS i RSS) oraz CPU całego drzewa procesów launchera."""
import os, sys, time
root=int(sys.argv[1]); secs=float(sys.argv[2]) if len(sys.argv)>2 else 5
def tree(pid):
    kids={}
    for p in filter(str.isdigit, os.listdir('/proc')):
        try: s=open(f'/proc/{p}/stat').read()
        except OSError: continue
        kids.setdefault(int(s.rsplit(')',1)[1].split()[1]),[]).append(int(p))
    out,todo=[],[pid]
    while todo:
        p=todo.pop(); out.append(p); todo+=kids.get(p,[])
    return out
def ticks(p):
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split(); return int(f[11])+int(f[12])
pids=tree(root); a={p:ticks(p) for p in pids}; t=time.time(); time.sleep(secs); dt=time.time()-t
hz=os.sysconf('SC_CLK_TCK'); tp=tr=tc=0
for p in pids:
    try:
        m={l.split(':')[0]:l.split(':')[1] for l in open(f'/proc/{p}/smaps_rollup').read().splitlines()[1:]}
        pss=int(m['Pss'].split()[0])/1024; rss=int(m['Rss'].split()[0])/1024; cpu=(ticks(p)-a[p])/hz/dt*100
    except OSError: continue
    tp+=pss; tr+=rss; tc+=cpu
    print(f"{open(f'/proc/{p}/comm').read().strip():18} PSS {pss:6.1f} MB  RSS {rss:6.1f} MB  CPU {cpu:5.1f}%")
print(f"{'RAZEM':18} PSS {tp:6.1f} MB  RSS {tr:6.1f} MB  CPU {tc:5.1f}% (100% = jeden wątek)")
