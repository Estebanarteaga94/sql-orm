"""Exercise saved sql! diagnostics over rust-analyzer's Language Server Protocol."""

import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[2]
SOURCE = r'''use sql_orm::prelude::*;

#[derive(FromRow)]
struct Id { id: i64 }

fn query(db: &impl DbContext) {
    let _ = sql!(db, Id, "SELECT bad_one FROM sales.orders");
    let _ = sql!(db, Id, r##"SELECT '🚀', bad_two FROM sales.orders"##);
    let _ = sql!(db, Id, r#"SELECT
        '東京', bad_three FROM sales.orders"#);
    let _ = sql!(db, Id, "SELECT '\u{1f680}', \
        b\u{61}d_four FROM sales.orders");
}
'''
ERRORS = ["bad_one", "bad_two", "bad_three", r"b\u{61}d_four"]


def read_messages(stream, inbox):
    while True:
        headers = {}
        while (line := stream.readline()) not in (b"\r\n", b""):
            name, value = line.decode().split(":", 1)
            headers[name.lower()] = value.strip()
        if not line:
            inbox.put(None)
            return
        inbox.put(json.loads(stream.read(int(headers["content-length"]))))


def send(server, **message):
    content = json.dumps({"jsonrpc": "2.0", **message}).encode()
    server.stdin.write(f"Content-Length: {len(content)}\r\n\r\n".encode() + content)
    server.stdin.flush()


def exercise(project, server, env):
    inbox = queue.Queue()
    threading.Thread(target=read_messages, args=(server.stdout, inbox), daemon=True).start()
    uri = (project / "src/lib.rs").as_uri()
    config = {"check": {"overrideCommand": [
        sys.executable, str(ROOT / "tools/sql-orm-editor-check.py"), "--offline"
    ]}}
    send(server, id=1, method="initialize", params={
        "processId": os.getpid(), "rootUri": project.as_uri(),
        "capabilities": {"general": {"positionEncodings": ["utf-16"]}},
        "initializationOptions": config,
    })

    def until(predicate):
        deadline = time.monotonic() + 180
        while True:
            msg = inbox.get(timeout=max(0, deadline - time.monotonic()))
            if msg is None:
                raise RuntimeError("rust-analyzer exited before publishing diagnostics")
            if "id" in msg and "method" in msg:
                send(server, id=msg["id"], result=None)
            elif predicate(msg):
                return

    until(lambda msg: msg.get("id") == 1 and "result" in msg)
    send(server, method="initialized", params={})
    send(server, method="textDocument/didOpen", params={"textDocument": {
        "uri": uri, "languageId": "rust", "version": 1, "text": SOURCE,
    }})
    send(server, method="textDocument/didSave", params={"textDocument": {"uri": uri}})

    def published(msg, expected):
        if msg.get("method") != "textDocument/publishDiagnostics" or msg["params"]["uri"] != uri:
            return False
        actual = set()
        for diag in msg["params"]["diagnostics"]:
            if "[sql-orm:" in diag["message"]:
                start, end = (diag["range"][k] for k in ("start", "end"))
                assert start["line"] == end["line"], diag
                line = SOURCE.splitlines()[start["line"]].encode("utf-16-le")
                actual.add(line[2 * start["character"]:2 * end["character"]].decode("utf-16-le"))
        if actual and expected and len(actual) == len(expected):
            assert actual == expected, (actual, expected)
        return actual == expected

    until(lambda msg: published(msg, set(ERRORS)))
    fixed = SOURCE
    for error in ERRORS:
        fixed = fixed.replace(error, "id")
    (project / "src/lib.rs").write_text(fixed)
    send(server, method="textDocument/didChange", params={"textDocument": {
        "uri": uri, "version": 2}, "contentChanges": [{"text": fixed}]})
    send(server, method="textDocument/didSave", params={"textDocument": {"uri": uri}})
    until(lambda msg: published(msg, set()))
    # Verify the repaired source also passes the underlying compiler check.
    subprocess.run(config["check"]["overrideCommand"], cwd=project, env=env,
                   stdout=subprocess.DEVNULL, check=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        project = Path(folder)
        (project / "src").mkdir()
        (project / "src/lib.rs").write_text(SOURCE)
        (project / "Cargo.toml").write_text(f"""[package]
name = "sql-editor-consumer"
version = "0.1.0"
edition = "2024"

[dependencies]
sql-orm = {{ path = "{ROOT}/crates/sql-orm", features = ["static-sql"] }}
""")
        shutil.copy(ROOT / "Cargo.lock", project)
        env = dict(os.environ, SQL_ORM_SNAPSHOT=str(ROOT /
                   "crates/sql-orm-sqlserver/tests/fixtures/static_catalog/model_snapshot.json"))
        env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
        # Populate the consumer lockfile before starting the language server.
        subprocess.run(["cargo", "metadata", "--format-version", "1"],
                       cwd=project, env=env, stdout=subprocess.DEVNULL, check=True)
        with subprocess.Popen(["rust-analyzer"], cwd=project, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            try:
                exercise(project, server, env)
            finally:
                server.terminate()
