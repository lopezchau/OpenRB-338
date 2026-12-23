# Compares the emulator's audio with the host's from the first audible sample.
import array,sys
def read(f):
    a=array.array('h',open(f,'rb').read());i=next(k for k,x in enumerate(a) if abs(x)>200);return a,i
a,i=read(sys.argv[1]);b,j=read(sys.argv[2]);best=None
for d in range(-600,601,2):
    if i+d<0: continue
    e=sum(abs(a[i+d+k]-b[j+k]) for k in range(0,1500,7))
    if best is None or e<best[0]: best=(e,d)
i+=best[1];n=min(len(a)-i,len(b)-j);e=p=m=0;same=0
for k in range(n):
    x=a[i+k]-b[j+k];e+=x*x;p+=b[j+k]**2;m=max(m,abs(x));same+=x==0
print(f"  compared {n} samples ({n/88234:.1f} s): identical {same/n*100:.2f}%, largest difference {m}, signal/difference ratio",'infinite' if e==0 else f"{10*__import__('math').log10(p/e):.1f} dB")
