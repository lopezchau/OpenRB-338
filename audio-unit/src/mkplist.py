import plistlib,sys
MANU="Orbs"
comps=[("Or38","OpenRB-338: OpenRB-338","OpenRB-338 (ReBirth RB-338): four sections on MIDI channels 1 to 4"),
("Orb2","OpenRB-338: OpenRB-338 (303-2)","OpenRB-338, every note to the second 303"),
("Orb8","OpenRB-338: OpenRB-338 (808)","OpenRB-338, every note to the 808"),
("Orb9","OpenRB-338: OpenRB-338 (909)","OpenRB-338, every note to the 909")]
y,md,_=sys.argv[2].split("."); m,d=int(md[:2]),int(md[2:])
v=((int(y)-2000)<<16)|(m<<8)|d
plistlib.dump({"CFBundleDevelopmentRegion":"en","CFBundleExecutable":"OpenRB-338","CFBundleIdentifier":"local.openrb338.audiounit",
"CFBundleInfoDictionaryVersion":"6.0","CFBundleName":"OpenRB-338","CFBundlePackageType":"BNDL","CFBundleSignature":"????",
"CFBundleShortVersionString":sys.argv[2],"CFBundleVersion":sys.argv[2],"LSMinimumSystemVersion":"12.0","NSHighResolutionCapable":True,
"AudioComponents":[{"type":"aumu","subtype":s,"manufacturer":MANU,"name":n,"description":t,"version":v,"factoryFunction":"OpenRB338Factory","sandboxSafe":True,"tags":["Synthesizer"]} for s,n,t in comps]},open(sys.argv[1],"wb"))
