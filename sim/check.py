import numpy as np, time
from astr_sim import *
r=np.random.default_rng(0)
# sanity 1: uncoded 16-FSK SER vs closed form
from math import comb,exp
snr=-22;tx=r.integers(0,16,(2000,72));Y,A=channel(r,tx,16,snr,5.)
print("SER sim",(np.abs(Y).argmax(2)!=tx).mean(),"theory",sum((-1)**(n+1)*comb(15,n)/(n+1)*exp(-n/(n+1)*A*A) for n in range(1,16)))
# sanity 2: fading power
Y,A=channel(r,tx,16,20,5.,"moderate");print("fading power/A^2",(np.abs(Y)**2).sum(2).mean()/A**2)
# sanity 3: FT8-like: 91 bits, 8-FSK 6.25 baud, 58 data symbols (published about -21 with OSD/AP-free)
t=time.time();print("FT8 DT bound 50%",threshold(lambda s:dt_fer(r,91,8,58,s,6.25,F=1000)),time.time()-t)
c=Binary(174,91);t=time.time();print("FT8-like BP 50%",threshold(lambda s:code_fer(r,c,8,s,6.25,F=400)),time.time()-t)
for nm,c in (("bin",Binary(288,144)),("gf16",GF16(72,36))):
  t=time.time();print(nm,[(s,code_fer(r,c,16,s,5.,F=400)) for s in (-22,-21,-20,-19,-18)],time.time()-t)
