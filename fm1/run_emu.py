# Runs the firmware in the emulator: python3 run_emu.py name ms "script" [emulator options]
import os,json,struct,subprocess,sys,array
O=os.environ['ORB'];R=os.environ['ROOT'];LL=os.environ['LL'];elf=O+'/app/target/pi32v2-none/release/orb-fm1'
name,ms,script=sys.argv[1:4];D=O+'/out/'+name;os.makedirs(D,exist_ok=True)
for f in os.listdir(D): os.remove(D+'/'+f)
d=open(elf+'.bin','rb').read();open(D+'/fw.bin','wb').write(bytes(288)+d)
env=dict(os.environ,FM1_STRICT='1',FM1_BENCH_KEYS=script,FM1_DUMPRAM=D+'/ram',FM1_BENCH_WAV=D+'/audio.raw',FM1_BENCH_JSON=D+'/r.json',FM1_BENCH_PANEL=D+'/panel.ppm')
subprocess.run([R+'/src/fm1-emu/target/release/fm1-live','--bin',D+'/fw.bin','--entry','0x02000120','--mhz','240','--bench',ms]+sys.argv[4:],env=env,stdout=open(D+'/log','w'),stderr=subprocess.STDOUT,timeout=110)
A={l.split()[2]:int(l.split()[0],16)-0x1c00000 for l in subprocess.run([LL+'/llvm-nm',elf],capture_output=True,text=True).stdout.splitlines() if len(l.split())==3}
r=open(D+'/ram','rb').read();g=lambda n,k:struct.unpack('<%dI'%k,r[A[n]:A[n]+4*k])
m=g('STATS',9);mem=g('HEAP_STATS',2);n=max(m[0],1);T=69632
a=array.array('h',open(D+'/audio.raw','rb').read())
print(f"[{name}] blocks {m[0]} | mean {m[6]/n/T*100:.1f}% | peak {m[2]/T*100:.1f}% | late {m[1]} (last one: no. {m[7]}) | engine faults {m[3]} | lost commands {m[4]} | lost scans {m[5]} | heap {mem[0]/1024:.0f} KB, allocations while running {mem[1]} | audio max {max(map(abs,a),default=0)}")
open(D+'/play','w').write(str(m[8]))
if 'TRACE' in A:
    lo,hi=A['__fm1_statics_end'],A['__sstack_top'];w=struct.unpack('<%dI'%((hi-lo)//4),r[lo:hi]);k=next(i for i,x in enumerate(w) if x!=0xA55AC33C);u=max(i for i,x in enumerate(w) if x==0xA55AC33C)
    print(f"   stack: {hi-lo} bytes reserved, at most {hi-lo-4*k} used while running (last intact mark at {hi-lo-4*u})")
    x=g('TRACE',1024);open(D+'/trace','w').write(' '.join(map(str,x[1:x[0]+1])))
print('  ',open(D+'/r.json').read().strip()[:300])
for l in open(D+'/log').read().splitlines()[-4:]: print('  |',l[:200])
subprocess.run(['sips','-s','format','png',D+'/panel.ppm','--out',D+'/panel.png'],capture_output=True)
