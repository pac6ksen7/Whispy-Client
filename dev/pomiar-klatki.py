#!/usr/bin/env python3
"""pomiar-klatki.py <id okna> <sekundy>: ile razy na sekundę zmienia się obraz okna (rozszerzenie X Damage)."""
import ctypes as c, sys, time
X=c.CDLL('libX11.so.6'); D=c.CDLL('libXdamage.so.1')
X.XOpenDisplay.restype=c.c_void_p
for f in ('XPending','XNextEvent','XFlush','XSync'): getattr(X,f).argtypes=[c.c_void_p]+([c.c_void_p] if f=='XNextEvent' else [c.c_int] if f=='XSync' else [])
D.XDamageCreate.argtypes=[c.c_void_p,c.c_ulong,c.c_int]; D.XDamageCreate.restype=c.c_ulong
D.XDamageSubtract.argtypes=[c.c_void_p,c.c_ulong,c.c_ulong,c.c_ulong]
D.XDamageQueryExtension.argtypes=[c.c_void_p,c.POINTER(c.c_int),c.POINTER(c.c_int)]
d=X.XOpenDisplay(None); e,r=c.c_int(),c.c_int(); D.XDamageQueryExtension(d,c.byref(e),c.byref(r))
dm=D.XDamageCreate(d,int(sys.argv[1],16),3); buf=(c.c_byte*192)()  # 3 = NonEmpty
end=time.time()+float(sys.argv[2]); n=0; stamps=[]
D.XDamageSubtract(d,dm,0,0); X.XSync(d,0)
while time.time()<end:
    if not X.XPending(d): time.sleep(.0003); continue
    X.XNextEvent(d,c.byref(buf))
    if c.cast(buf,c.POINTER(c.c_int))[0]==e.value:
        stamps.append(time.time()); D.XDamageSubtract(d,dm,0,0); X.XFlush(d)
g=sorted(b-a for a,b in zip(stamps,stamps[1:]))
print(f"{len(stamps)/float(sys.argv[2]):.0f} klatek/s" + (f", mediana odstępu {g[len(g)//2]*1000:.1f} ms, p95 {g[int(len(g)*.95)]*1000:.1f} ms" if g else ""))
