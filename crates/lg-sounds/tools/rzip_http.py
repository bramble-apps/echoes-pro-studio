import io, urllib.request, zipfile
WANT=1<<20
class HttpFile(io.RawIOBase):
    def __init__(s, url):
        s.url=url; s.pos=0
        r=urllib.request.urlopen(urllib.request.Request(url,headers={'Range':'bytes=0-0'}))
        s.size=int(r.headers['Content-Range'].split('/')[1]); s.buf=(0,b'')
    def seekable(s): return True
    def readable(s): return True
    def tell(s): return s.pos
    def seek(s,o,w=0):
        s.pos = o if w==0 else s.pos+o if w==1 else s.size+o; return s.pos
    def read(s,n=-1):
        if n<0: n=s.size-s.pos
        n=min(n,s.size-s.pos)
        if n<=0: return b''
        b0,bb=s.buf
        if not(b0<=s.pos and s.pos+n<=b0+len(bb)):
            want=max(n,WANT)
            end=min(s.size,s.pos+want)-1
            got=b''
            for t in range(30):
                try:
                    r=urllib.request.urlopen(urllib.request.Request(s.url,headers={'Range':f'bytes={s.pos+len(got)}-{end}'}),timeout=60)
                    got+=r.read()
                    break
                except Exception as e:
                    import http.client,time
                    if isinstance(e,http.client.IncompleteRead): got+=e.partial
                    time.sleep(min(60,2+t*3))
            s.buf=(s.pos,got); b0,bb=s.buf
        d=bb[s.pos-b0:s.pos-b0+n]; s.pos+=len(d); return d
    def readinto(s,b):
        d=s.read(len(b)); b[:len(d)]=d; return len(d)
def open_zip(url): return zipfile.ZipFile(io.BufferedReader(HttpFile(url),1<<16))
