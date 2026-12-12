"""Exercise real rust-analyzer go-to-definition over its LSP interface.

Run with a compatible rust-analyzer on PATH (rustup component add rust-analyzer).
"""

import argparse
import json
import os
import queue
import subprocess
import threading
import time
from pathlib import Path
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parent


class Lsp:
    def __init__(self, executable):
        self.process = subprocess.Popen(
            [executable],
            cwd=ROOT,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self._reader, daemon=True).start()

    def _reader(self):
        stream = self.process.stdout
        if stream == None:
            raise ValueError("stdoiut stream is None")

        try:
            while True:
                headers = {}
                while True:
                    line = stream.readline()
                    if not line:
                        raise EOFError("rust-analyzer closed stdout")
                        return
                    if line in (b"\r\n", b"\n"):
                        break
                    key, value = line.decode("ascii").split(":", 1)
                    headers[key.lower()] = value.strip()
                size = int(headers["content-length"])
                payload = stream.read(size)
                if len(payload) != size:
                    raise EOFError("incomplete LSP message")
                self.messages.put(json.loads(payload))
        except EOFError as exc:
            self.messages.put(exc)

    def send(self, message):
        payload = json.dumps({"jsonrpc": "2.0", **message}).encode("utf-8")

        stream = self.process.stdin
        if stream == None:
            raise ValueError("stdin stream is None")

        stream.write(
            f"Content-Length: {len(payload)}\r\n\r\n".encode("ascii") + payload
        )
        stream.flush()

    def notify(self, method, params):
        self.send({"method": method, "params": params})

    def request(self, method, params, timeout=30):
        self.next_id += 1
        request_id = self.next_id
        self.send({"id": request_id, "method": method, "params": params})
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"rust-analyzer did not answer {method}")
            try:
                message = self.messages.get(timeout=remaining)
            except queue.Empty as exc:
                raise TimeoutError(f"rust-analyzer did not answer {method}") from exc
            if isinstance(message, Exception):
                raise message
            # Service requests from the language server while awaiting our response.
            if "method" in message and "id" in message:
                if message["method"] == "workspace/configuration":
                    result = [None] * len(message.get("params", {}).get("items", []))
                elif message["method"] == "workspace/workspaceFolders":
                    result = [{"uri": ROOT.as_uri(), "name": ROOT.name}]
                else:
                    result = None
                self.send({"id": message["id"], "result": result})
            elif message.get("id") == request_id and "method" not in message:
                if "error" in message:
                    raise RuntimeError(message["error"])
                return message.get("result")

    def close(self):
        try:
            self.request("shutdown", None, timeout=3)
            self.notify("exit", None)
            self.process.wait(timeout=3)
        except (TimeoutError, EOFError, OSError, RuntimeError, subprocess.TimeoutExpired):
            self.process.kill()
            self.process.wait()


def position(source, fragment, token, occurrence=0):
    text = source.read_text(encoding="utf-8")
    matches = []
    offset = 0

    assert fragment, "Navigation marker cannot be empty"

    while True:
        index = text.find(fragment, offset)
        if index == -1:
            break
        matches.append(index)
        offset = index + len(fragment)

    assert matches, f"Navigation marker not found in {source}: {fragment!r}"

    assert 0 <= occurrence < len(matches), (
        f"Invalid occurrence {occurrence} in {source}: "
        f"{fragment!r} has {len(matches)} matches"
    )

    assert token in fragment, f"Token {token!r} not found in {fragment!r}"

    index = matches[occurrence] + fragment.index(token)
    line = text.count("\n", 0, index)
    line_start = text.rfind("\n", 0, index) + 1
    return {
        "line": line,
        "character": len(text[line_start:index].encode("utf-16-le")) // 2,
    }


def target_paths(result):
    if not result:
        return []
    if isinstance(result, dict):
        result = [result]
    return [
        unquote(urlparse(item.get("targetUri", item.get("uri", ""))).path).replace(
            "\\", "/"
        )
        for item in result
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--rust-analyzer", default=os.environ.get("RUST_ANALYZER", "rust-analyzer")
    )
    parser.add_argument(
        "--timeout",
        type=int,
        default=180,
        help="seconds to wait for indexing per check",
    )
    args = parser.parse_args()
    # Build the proc-macro dylib before requesting navigation. This also makes
    # an invalid example or dependency graph an immediate, visible failure.
    subprocess.run(
        [os.environ.get("CARGO", "cargo"), "check", "--all-features"],
        cwd=ROOT,
        check=True,
    )
    lsp = Lsp(args.rust_analyzer)
    try:
        lsp.request(
            "initialize",
            {
                "processId": os.getpid(),
                "rootUri": ROOT.as_uri(),
                "workspaceFolders": [{"uri": ROOT.as_uri(), "name": ROOT.name}],
                "capabilities": {
                    "workspace": {"workspaceFolders": True},
                    "textDocument": {"definition": {"linkSupport": True}},
                },
                "initializationOptions": {
                    "cargo": {"features": "all"},
                    "procMacro": {"enable": True},
                    "checkOnSave": False,
                },
            },
            timeout=60,
        )
        lsp.notify("initialized", {})
        checks = [
            ("src/main.rs", "mod chat;", "chat", "src/chat.rs"),
            ("src/chat.rs", "mod messages;", "messages", "src/chat/messages.rs"),
            (
                "src/chat/messages.rs",
                "mod history;",
                "history",
                "src/chat/messages/history.rs",
            ),
            ("src/chat.rs", "use crate::AppState;", "AppState", "src/main.rs"),
            (
                "src/chat.rs",
                "use self::helpers::format_rooms;",
                "format_rooms",
                "src/chat/helpers.rs",
            ),
            # These last two intentionally test macro-expanded symbols too.
            (
                "src/chat.rs",
                "format_rooms(&state.server_name)",
                "format_rooms",
                "src/chat/helpers.rs",
            ),
            (
                "src/main.rs",
                ".service(chat::controller())",
                "controller",
                "src/chat.rs",
            ),
        ]
        for relative in dict.fromkeys(check[0] for check in checks):
            source = ROOT / relative
            lsp.notify(
                "textDocument/didOpen",
                {
                    "textDocument": {
                        "uri": source.as_uri(),
                        "languageId": "rust",
                        "version": 1,
                        "text": source.read_text(encoding="utf-8"),
                    }
                },
            )
        for relative, fragment, token, expected in checks:
            source = ROOT / relative
            params = {
                "textDocument": {"uri": source.as_uri()},
                "position": position(source, fragment, token),
            }
            deadline = time.monotonic() + args.timeout
            last = None
            while time.monotonic() < deadline:
                try:
                    last = target_paths(lsp.request("textDocument/definition", params))
                    if any(path.endswith("/" + expected) for path in last):
                        print(f"PASS: {relative} [{token}] -> {expected}", flush=True)
                        break
                except RuntimeError as exc:
                    last = str(exc)  # workspace may still be indexing
                time.sleep(1)
            else:
                raise AssertionError(
                    f"navigation failed: {relative} [{token}] -> {expected}; got {last}"
                )
    finally:
        lsp.close()


if __name__ == "__main__":
    main()
