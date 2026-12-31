import hashlib
import os
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

port, folder, behaviour_file = int(sys.argv[1]), os.path.realpath(sys.argv[2]), Path(sys.argv[3])


class FakeStorage(BaseHTTPRequestHandler):
    def stored_file(self):
        file_name = self.path.split("?")[0].strip("/").replace("/", "__")
        file_path = os.path.normpath(os.path.join(folder, file_name))
        if not file_path.startswith(folder + os.sep):
            raise ValueError("the key names a file outside the storage folder")
        return Path(file_path)

    def refuse(self, status, code):
        body = f"<Error><Code>{code}</Code><Message>{code}</Message></Error>".encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/xml")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def is_signed_for_auto(self):
        return "/auto/s3/aws4_request" in self.headers.get("Authorization", "")

    def do_PUT(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if not self.is_signed_for_auto():
            return self.refuse(400, "InvalidRegionName")
        behaviour = behaviour_file.read_text().strip()
        if behaviour == "refuses-uploads":
            return self.refuse(403, "AccessDenied")
        if self.stored_file().exists() and behaviour != "has-no-lock":
            if behaviour == "breaks-after-storing":
                return self.refuse(403, "AccessDenied")
            return self.refuse(409, "ObjectLockedByBucketPolicy")
        if behaviour == "loses-the-end":
            body = body[:-1]
        self.stored_file().write_bytes(body)
        self.send_response(200)
        self.send_header("ETag", f'"{hashlib.md5(body).hexdigest()}"')
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_HEAD(self):
        if not self.stored_file().exists():
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Length", str(self.stored_file().stat().st_size))
        self.end_headers()

    def log_message(self, *_):
        pass


HTTPServer(("127.0.0.1", port), FakeStorage).serve_forever()
