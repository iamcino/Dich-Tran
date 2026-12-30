# Nới mạng từ 512 lên 1024 nút: giữ nguyên nửa cũ, nửa mới bắt đầu ngẫu nhiên với đầu ra gần 0.
import sys,random,struct,array
src,out,seed=sys.argv[1],sys.argv[2],int(sys.argv[3]); b=open(src,'rb').read(); random.seed(seed)
H=512; G=4 if b[:8]==b'DTNET\0\0\x03' else 1; I=14*90; assert len(b)==8+(G*I+1+16)*H*2+32
a=array.array('h'); a.frombytes(b[8:-32]); o=array.array('h')
rows=[[random.randint(-25,25) for _ in range(H)] for _ in range(I)]
for r in range(G*I+1+16):
    o.extend(a[r*H:r*H+H])
    if r<G*I: o.extend(rows[r%I])
    elif r==G*I: o.extend([76]*H)
    else: o.extend([random.choice((-1,1)) for _ in range(H)])
open(out,'wb').write(b[:8]+o.tobytes()+b[-32:])
