"""Read the two diagnostic tags on stdin. Drop everything outside the fixed event list."""
import re
import sys

allowed = set(('applyOps caught', 'attach false', 'attach true', 'clear submitted', 'cover added', 'cover faded', 'cover hidden', 'detach false', 'detach true', 'egl post rejected', 'egl wait begin', 'egl wait end', 'handoff cleared', 'handoff first update', 'handoff shown', 'pip entered', 'pip exited', 'react direct cleared', 'react direct destroy', 'rebind pending', 'recovery deferred', 'recovery reset', 'release inline', 'renderer post rejected', 'renderer wait begin', 'renderer wait end', 'root attached nonvisible', 'root attached visible', 'root finish empty', 'root finish nonvisible', 'root finish visible', 'snapshot added', 'snapshot faded', 'snapshot hidden', 'surface closed', 'texture framework', 'texture released', 'tile invisible', 'tile parked', 'tile retired', 'tile visible'))
startup = {
    'quiet: diagnostic UI pass-through': 'control loaded',
    'quiet: native UI, host-call and gateway filters installed': 'filters loaded',
}
stop = re.compile(r'quiet: (?:Java applyOps failed|invalid child edit|(?:child list|UI batch|hidden nodes|UI tree|expanded child lists|restored child lists) over cap|missing child list|UI tree lock poisoned|UI batch could not be mirrored|UI batch over op cap|too many props in a filtered batch); UI filtering off(?: until restart)?')
call = re.compile(r'quiet: call UI source=(marker|mirror) action=(pass|repair) ops=([0-9]{1,5}) us=([0-9]{1,10})')
collapsed = re.compile(r'quiet: collapsed ([0-9]{1,5}) UI node\(s\)')
prefix = re.compile(r'(?:[0-9]{2}-[0-9]{2} )?([0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3})\s+[IWE]/(SleepyProbe|PhoenixJS)\s*\(\s*[0-9]+\):\s*(.{1,140})')

def safe(line):
    m = prefix.fullmatch(line.rstrip())
    if not m:
        return None
    t, tag, msg = m.groups()
    if tag == 'SleepyProbe':
        event = msg if msg in allowed else None
    else:
        event = startup.get(msg)
        if stop.fullmatch(msg):
            event = 'UI filtering off'
        elif (hit := call.fullmatch(msg)):
            event = 'call {} {} ops={} us={}'.format(*hit.groups())
        elif (hit := collapsed.fullmatch(msg)):
            event = 'collapsed ' + hit[1]
    return t + ' ' + event if event else None

if __name__ == '__main__':
    try:
        for record in sys.stdin:
            if output := safe(record):
                print(output, flush=True)
    except (BrokenPipeError, KeyboardInterrupt):
        pass
