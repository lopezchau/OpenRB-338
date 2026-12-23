# Runs the benchmark firmware in the emulator and compares its audio with the host's.
import os,re,struct,subprocess,sys
O=os.environ['ORB'];R=os.environ['ROOT'];LL=os.environ['LL'];elf=O+'/bench/target/pi32v2-none/release/orb-fm1'
os.makedirs(O+'/out',exist_ok=True);b=O+'/out/fw.bin';ram=O+'/out/ram.bin'
subprocess.run([R+'/src/fm1-rust/target/release/fm1','package',elf],check=True,stdout=subprocess.DEVNULL);d=open(elf+'.bin','rb').read();open(b,'wb').write(bytes(288)+d)
if os.path.exists(ram): os.remove(ram)
subprocess.run([R+'/src/fm1-emu/target/release/fm1-live','--bin',b,'--entry','0x02000120','--mhz','240','--bench','9000'],env=dict(os.environ,FM1_STRICT='1',FM1_BENCH_NOKEYS='1',FM1_DUMPRAM=ram),stdout=open(O+'/out/log','w'),stderr=subprocess.STDOUT,timeout=280)
A={l.split()[2]:int(l.split()[0],16)-0x1c00000 for l in subprocess.run([LL+'/llvm-nm',elf],capture_output=True,text=True).stdout.splitlines() if len(l.split())==3}
d=open(ram,'rb').read();r=struct.unpack('<75I',d[A['RESULT']:A['RESULT']+300]);v=dict(zip(['state','heap','blocks','sum','max','over','hash','init','line'],r[2:11]));n=max(v['blocks'],1)
print('state %d | RAM %d KB | blocks %d | mean %.1f%% | peak %.1f%% | past deadline %d | hash %08x'%(v['state'],v['heap']/1024,v['blocks'],v['sum']/n/696.32,v['max']/696.32,v['over'],v['hash']))
import array
h=array.array('h',open(O+'/data/host.raw','rb').read());ref=0
for x in h: ref=((ref<<5|ref>>27)&0xffffffff)^((x&0xffff)*0x9E3779B1&0xffffffff)
print('host %08x: %s'%(ref,'IDENTICAL' if ref==v['hash'] and v['state']==4 else 'DIFFERENT'))
if v['state']==99: print('panic at line',v['line'],''.join(chr(c) for c in r[11:71] if c)[::-1])
