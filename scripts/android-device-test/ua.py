# UI Automator helpers for release builds (no DevTools). usage:
#   ua.py tap "<text substring>"     tap first node whose text/content-desc contains it
#   ua.py wait "<text>" [timeout]     poll until a node contains text; print elapsed seconds
import re, subprocess, sys, time
def dump():
    subprocess.run(['adb','shell','uiautomator','dump','/sdcard/ui.xml'],capture_output=True)
    return subprocess.run(['adb','shell','cat','/sdcard/ui.xml'],capture_output=True,text=True).stdout
def find(xml, needle):
    for m in re.finditer(r'<node [^>]*>', xml):
        n = m.group(0)
        t = (re.search(r'text="([^"]*)"', n) or [None,''])[1] + ' ' + (re.search(r'content-desc="([^"]*)"', n) or [None,''])[1]
        if needle in t:
            b = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n)
            a,b2,c,d = map(int, b.groups()); return ((a+c)//2, (b2+d)//2)
    return None
cmd, needle = sys.argv[1], sys.argv[2]
if cmd == 'tap':
    p = find(dump(), needle)
    if not p: print('NOT FOUND'); sys.exit(1)
    subprocess.run(['adb','shell','input','tap',str(p[0]),str(p[1])]); print('tapped', p)
elif cmd == 'wait':
    t0 = time.time(); limit = float(sys.argv[3]) if len(sys.argv) > 3 else 120
    while time.time() - t0 < limit:
        if find(dump(), needle): print(f'{time.time()-t0:.1f}s'); sys.exit(0)
    print('TIMEOUT'); sys.exit(1)
