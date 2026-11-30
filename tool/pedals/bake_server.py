#!/usr/bin/env python3
"""Bakes the pedal enclosures for Studio (crates/lg-app/assets/pedals/).

  1. python3 render_pedal.py            (in a work folder: writes the part sprites and body maps)
  2. python3 bake_server.py <work folder> <out folder>
     then open http://127.0.0.1:8097/index.html#export in a browser (any; it waits for the web
     fonts) and wait for "DONE" here. The page POSTs each pedal's baked enclosure.
  3. python3 pack_assets.py <work folder> <out folder> crates/lg-app/assets/pedals

Serves this folder's page and scripts and the work folder's PNGs on 127.0.0.1 only; POST /save/<name>
writes <out folder>/<name>."""
import http.server, os, sys, threading

HERE = os.path.dirname(os.path.abspath(__file__))
WORK, OUT = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
os.makedirs(OUT, exist_ok=True)


class H(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        name = os.path.basename(path.split("?")[0].split("#")[0]) or "index.html"
        for d in (HERE, WORK):
            if os.path.exists(os.path.join(d, name)):
                return os.path.join(d, name)
        return os.path.join(WORK, name)

    def do_POST(self):
        name = os.path.basename(self.path)
        data = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if name == "DONE":
            print("DONE", flush=True)
            threading.Thread(target=self.server.shutdown).start()
        else:
            with open(os.path.join(OUT, name), "wb") as f:
                f.write(data)
            print("saved", name, len(data), flush=True)
        self.send_response(200)
        self.end_headers()

    def log_message(self, *a):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", 8097), H).serve_forever()
