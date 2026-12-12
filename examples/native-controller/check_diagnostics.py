"""Check original syntax, semantic and macro-error source spans in native controllers.

Requires Cargo/Rust 1.88+ and Python 3. Only a temporary copy is modified.
"""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

EXAMPLE = Path(__file__).resolve().parent
LIBRARY = EXAMPLE.parents[1] / "axum-service-routes"


def cargo_check(cargo, package, target, *, expect_success=False):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_TERM_COLOR="never")
    result = subprocess.run(
        [
            *cargo,
            "check",
            "--manifest-path",
            str(package / "Cargo.toml"),
            "--bin",
            "native-controller-example",
            "--message-format=json",
        ],
        cwd=package,
        env=env,
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        check=False,
    )
    errors = []
    for line in result.stdout.splitlines():
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            continue
        if record.get("reason") == "compiler-message":
            message = record["message"]
            if message.get("level") == "error":
                errors.append(message)
    report = (
        result.stderr
        + "\n"
        + "\n".join(
            message.get("rendered") or message.get("message", "") for message in errors
        )
    )
    if expect_success and result.returncode:
        raise AssertionError(
            f"valid baseline failed (exit {result.returncode}):\n{report}"
        )
    if not expect_success and (result.returncode == 0 or not errors):
        raise AssertionError(
            f"expected rustc diagnostics (exit {result.returncode}):\n{report}"
        )
    return errors, report


def matches_file(name, relative):
    name = name.replace("\\", "/")
    return name == relative or name.endswith("/" + relative)


def check_syntax(cargo, package, target, relative, suffix):
    source = package / relative
    original = source.read_bytes()
    # Include a newline before the invalid item and allow an EOF diagnostic
    # on the next line rather than depending on an exact rustc error string.
    broken = original.rstrip(b"\r\n") + b"\n\n" + suffix.encode("utf-8") + b"\n"
    first_line = original.rstrip(b"\r\n").count(b"\n") + 3
    last_line = broken.count(b"\n") + 1
    try:
        source.write_bytes(broken)
        errors, report = cargo_check(cargo, package, target)
        found = any(
            span.get("is_primary")
            and matches_file(span.get("file_name", ""), relative)
            and first_line <= span.get("line_start", 0) <= last_line
            for message in errors
            for span in message.get("spans", [])
        )
        if not found:
            raise AssertionError(
                f"no primary source diagnostic for {relative}:{first_line}-{last_line}\n{report}"
            )
        print(f"PASS: primary rustc diagnostic in {relative} ({suffix!r})", flush=True)
    finally:
        source.write_bytes(original)


def check_replacement(
    cargo, package, target, relative, marker, replacement, expected_message
):
    source = package / relative
    original = source.read_bytes()
    assert original.count(marker) == 1, f"ambiguous or missing marker in {relative}"
    line = original[: original.index(marker)].count(b"\n") + 1
    try:
        source.write_bytes(original.replace(marker, replacement, 1))
        errors, report = cargo_check(cargo, package, target)
        found = any(
            expected_message in message.get("message", "")
            and any(
                span.get("is_primary")
                and matches_file(span.get("file_name", ""), relative)
                and span.get("line_start") == line
                for span in message.get("spans", [])
            )
            for message in errors
        )
        if not found:
            raise AssertionError(
                f"missing primary diagnostic at {relative}:{line} ({expected_message})\n{report}"
            )
        print(
            f"PASS: original primary diagnostic at {relative}:{line} ({expected_message})",
            flush=True,
        )
    finally:
        source.write_bytes(original)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--toolchain", help="optional rustup toolchain, e.g. 1.88.0")
    args = parser.parse_args()
    cargo = [os.environ.get("CARGO", "cargo")]
    if args.toolchain:
        cargo.append("+" + args.toolchain)
    with tempfile.TemporaryDirectory(prefix="asr-diagnostics-") as directory:
        directory = Path(directory)
        package = directory / "example"
        target = directory / "target"
        shutil.copytree(
            EXAMPLE,
            package,
            ignore=shutil.ignore_patterns(
                "target", "Cargo.lock", "__pycache__", ".git"
            ),
        )
        manifest = package / "Cargo.toml"
        text = manifest.read_text(encoding="utf-8")
        original = 'path = "../../axum-service-routes"'
        assert original in text, "example dependency path changed"
        manifest.write_text(
            text.replace(
                original,
                "path = "
                + json.dumps(LIBRARY.resolve().as_posix(), ensure_ascii=False),
            ),
            encoding="utf-8",
        )
        cargo_check(cargo, package, target, expect_success=True)
        print("PASS: valid example baseline", flush=True)
        check_syntax(cargo, package, target, "src/chat.rs", "error")
        check_syntax(cargo, package, target, "src/chat/messages.rs", "error")
        check_syntax(cargo, package, target, "src/chat/messages.rs", "fn broken( {")
        check_syntax(cargo, package, target, "src/chat/messages/history.rs", "error")
        check_replacement(
            cargo,
            package,
            target,
            "src/chat.rs",
            b"format_rooms(&state.server_name)",
            b"123",
            "mismatched types",
        )
        check_replacement(
            cargo,
            package,
            target,
            "src/chat/messages.rs",
            b'format!("Messages on {}", state.server_name)',
            b"undefined_variable",
            "cannot find value",
        )
        check_replacement(
            cargo,
            package,
            target,
            "src/chat/messages/history.rs",
            b'{ "History" }',
            b"{ 123 }",
            "mismatched types",
        )
        check_replacement(
            cargo,
            package,
            target,
            "src/chat.rs",
            b'#[get("/source")]',
            b'#[get("/source", invalid_option)]',
            "unknown or duplicate route option",
        )
        cargo_check(cargo, package, target, expect_success=True)
        print("PASS: restored example compiles", flush=True)


if __name__ == "__main__":
    main()
