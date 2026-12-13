#!/usr/bin/python3
"""Publish only the validated public news document to the existing server-sync branch."""
import hashlib, json, os, stat, subprocess
from pathlib import Path

root = Path.home() / 'lunatic-server'
source = root / 'config/changelog.json'
stamp = root / '.changelog-published'
limit = 128 * 1024
if source.parent.is_symlink():
    raise ValueError("Unexpected config path")
with os.fdopen(os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK),'rb') as f:
    st = os.fstat(f.fileno())
    if not stat.S_ISREG(st.st_mode) or st.st_nlink != 1 or st.st_uid != os.getuid():
        raise ValueError("Unexpected config file")
    data = f.read(limit + 1)
if len(data) > limit:
    raise ValueError('News document too large')
digest = hashlib.sha256(data).hexdigest()
if stamp.is_file() and stamp.read_text().strip() == digest:
    raise SystemExit(0)

def strings(value, maximum):
    return isinstance(value, list) and len(value) <= maximum and all(isinstance(x,str) for x in value)

text = data.decode('utf8')
doc = json.loads(text)
if (not isinstance(doc,dict) or set(doc) != {'title','paragraphs','entries'}
    or not isinstance(doc['title'],str) or not doc['title'].strip() or len(doc['title'].encode()) > 256
    or not strings(doc['paragraphs'],32) or not isinstance(doc['entries'],list)
    or len(doc['entries']) > 256 or not all(isinstance(e,dict) and set(e)=={'heading','changes'}
    and isinstance(e['heading'],str) and strings(e['changes'],64) for e in doc['entries'])):
    raise ValueError('Invalid public news schema')

def api(endpoint, body=None, method='POST'):
    cmd = ['/usr/bin/gh','api','repos/eltanschauung/horizon/git/'+endpoint]
    if body is not None:
        cmd += ['-X',method,'--input','-']
    result = subprocess.run(cmd,input=json.dumps(body).encode() if body else None,
                            capture_output=True,timeout=25)
    if result.returncode:
        raise RuntimeError('GitHub news publication failed')
    return json.loads(result.stdout)

parent = api('ref/heads/server-sync')['object']['sha']
base = api('commits/'+parent)['tree']['sha']
entries = [dict(path='changelog.'+suffix, mode='100644', type='blob', content=content)
           for suffix,content in [('json',text),('sha256',digest+'\n')]]
tree = api('trees',dict(base_tree=base,tree=entries))['sha']
if tree != base:
    commit = api('commits',dict(message='Refresh Whalecraft News',tree=tree,parents=[parent]))['sha']
    api('refs/heads/server-sync',dict(sha=commit,force=False),'PATCH')
tmp = stamp.with_suffix('.tmp-news')
with tmp.open('x') as f:
    f.write(digest+'\n')
tmp.replace(stamp)
print('Published public news',digest)
