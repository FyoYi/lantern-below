from pathlib import Path
def read(f):return Path(f).read_text(encoding="utf8")
import struct,re
tt=Path('assets/fonts/lantern-ui-sc.ttf').read_bytes()
u=lambda p:struct.unpack_from('>H',tt,p)[0]
v=lambda p:struct.unpack_from('>I',tt,p)[0]
base=next(v(i+8) for i in range(12,12+16*u(4),16)if tt[i:i+4]==b'cmap')
tables=[base+v(i+4) for i in range(base+4,base+4+u(base+2)*8,8)]
def lookup(c):
 a=ord(c)
 for t in tables:
  if u(t)!=4:continue
  n=u(t+6)//2
  for i in range(n):
   k=t+14+i*2
   if a>u(k):continue
   start=u(k+2*n+2)
   if a<start:break
   d=u(k+4*n+2);p=k+6*n+2;off=u(p)
   return (d+(u(p+off+(a-start)*2)if off else a))%65536
 return 0
print('formats',[u(t) for t in tables],'indices',[(c,lookup(c)) for c in '−→-+<>×·°…'])
for f in [*Path('src/menu').glob('*.rs'),*Path('src/online').glob('*.rs'),*map(Path,['src/online.rs','src/hub.rs','src/guard_editor.rs','src/gun_menu.rs'])]:
 chars=set(''.join(re.findall(r'"([^"\n]*)"',read(f))))
 miss=''.join(sorted(c for c in chars if ord(c)>127 and not lookup(c)))
 print(f,miss or 'OK');assert not miss
