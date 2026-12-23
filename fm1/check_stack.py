# Checks the compiled firmware: the main program must not reach into the interrupt stack.
import os,re,subprocess,sys
elf=os.environ['ORB']+'/app/target/pi32v2-none/release/orb-fm1'
t=subprocess.run([os.environ['LL']+'/llvm-objdump','-d','--no-show-raw-insn',elf],capture_output=True,text=True).stdout
f=None;u={}
for l in t.splitlines():
    m=re.match(r'^[0-9a-f]+ <(.*)>:',l)
    if m:
        if not m[1].startswith('.L'): f=m[1]
        continue
    m=re.search(r'sp \+= -(\d+)',l)
    if m and f: u[f]=u.get(f,0)+int(m[1])
p=[(k,v) for k,v in u.items() if 'RTICX_START' in k or k=='main'];total=sum(v for _,v in p)
large={k[-60:]:v for k,v in u.items() if v>1500}
print('main program stack:',total,'bytes of 8192;','large functions:',large)
assert any('RTICX_START' in k for k in u) or 'RTICX_START' in t,'startup function not found'
if total>4096: sys.exit('ERROR: the main program overruns the interrupt stack')
