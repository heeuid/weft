"""A language server for weft's tests, standard library only.

Every word "bad" in an open file is an error; a hover says the word under
it; a word's definition is where it first is in the file, its references
everywhere it is. Columns count UTF-16 units (the protocol's own). Once
initialized it asks weft for its settings ("fake" section) and says what
it got in a log message. `--crash-on-open` ends it as a file is opened.
"""

import json
import re
import sys

out = sys.stdout.buffer
inp = sys.stdin.buffer
docs = {}
asked = 1000
crash_on_open = "--crash-on-open" in sys.argv


def write(msg):
    body = json.dumps(msg).encode("utf-8")
    out.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    out.flush()


def read():
    length = None
    while True:
        line = inp.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        k, _, v = line.decode("ascii").partition(":")
        if k.strip().lower() == "content-length":
            length = int(v)
    return json.loads(inp.read(length).decode("utf-8"))


def u16(s):
    return len(s.encode("utf-16-le")) // 2


def words(text):
    """(line, start, end, word) of every word, columns in UTF-16 units."""
    for n, line in enumerate(text.split("\n")):
        for m in re.finditer(r"\w+", line):
            yield n, u16(line[:m.start()]), u16(line[:m.end()]), m.group()


def rng(n, a, b):
    return {"start": {"line": n, "character": a}, "end": {"line": n, "character": b}}


def word_at(uri, pos):
    for n, a, b, w in words(docs.get(uri, "")):
        if n == pos["line"] and a <= pos["character"] <= b:
            return w
    return None


def publish(uri, version):
    diags = [{"range": rng(n, a, b), "severity": 1, "source": "fake", "code": "bad-word", "message": "bad is bad"}
             for n, a, b, w in words(docs[uri]) if w == "bad"]
    write({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "version": version, "diagnostics": diags}})


while True:
    msg = read()
    if msg is None:
        break
    method, params, mid = msg.get("method"), msg.get("params") or {}, msg.get("id")
    if method == "initialize":
        write({"jsonrpc": "2.0", "id": mid, "result": {
            "capabilities": {"textDocumentSync": 1, "hoverProvider": True, "definitionProvider": True, "referencesProvider": True},
            "serverInfo": {"name": "fake-lsp", "version": "1.0"}}})
    elif method == "initialized":
        write({"jsonrpc": "2.0", "id": asked, "method": "workspace/configuration", "params": {"items": [{"section": "fake"}]}})
    elif method is None and mid == asked:
        write({"jsonrpc": "2.0", "method": "window/logMessage", "params": {"type": 3, "message": "settings: " + json.dumps(msg.get("result"))}})
    elif method == "textDocument/didOpen":
        if crash_on_open:
            sys.stderr.write("fake-lsp: crashing as asked\n")
            sys.stderr.flush()
            sys.exit(3)
        d = params["textDocument"]
        docs[d["uri"]] = d["text"]
        publish(d["uri"], d["version"])
    elif method == "textDocument/didChange":
        d = params["textDocument"]
        docs[d["uri"]] = params["contentChanges"][-1]["text"]
        publish(d["uri"], d["version"])
    elif method == "textDocument/didClose":
        docs.pop(params["textDocument"]["uri"], None)
    elif method == "textDocument/hover":
        w = word_at(params["textDocument"]["uri"], params["position"])
        said = "word `%s`" % w
        if w == "long":
            # As a library's documentation: paragraphs of long lines, code.
            para = "This function does a great many things, each of them described here at some length so that the text runs well past one line of the box. "
            said = "\n\n".join([para * 3] * 16 + ["```python\nlong(a, b, c)\n```"])
        write({"jsonrpc": "2.0", "id": mid, "result": {"contents": {"kind": "markdown", "value": said}} if w else None})
    elif method in ("textDocument/definition", "textDocument/references"):
        uri = params["textDocument"]["uri"]
        w = word_at(uri, params["position"])
        found = [{"uri": uri, "range": rng(n, a, b)} for n, a, b, x in words(docs.get(uri, "")) if w and x == w]
        write({"jsonrpc": "2.0", "id": mid, "result": found[:1] if method.endswith("definition") else found})
    elif method == "shutdown":
        write({"jsonrpc": "2.0", "id": mid, "result": None})
    elif method == "exit":
        break
    elif mid is not None:
        write({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "no such method: %s" % method}})
