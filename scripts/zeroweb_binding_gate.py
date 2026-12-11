#!/usr/bin/env python3
"""Source -> artifact -> WPT evidence binding, Python 3.10+, POSIX.

This is a conservative reference implementation, not a hermetic build system.
It trusts the compiler, declared guard and account owning the private snapshots.
All tracked files are frozen; untracked inputs require explicit --add. No Git
writes are made to the source repository. Every bundle gets a fresh Cargo target.
BOUND means attributable evidence, not that the browser passed its acceptance gate.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import signal
import stat
import subprocess
import sys
import time
import uuid

SCHEMA = "zeroweb.binding.v1"
STATUSES = {"Pass", "Fail", "Timeout", "Unsupported", "NotRun", "PreconditionFailed"}


class GateError(RuntimeError):
    pass


def require(condition, message):
    if not condition:
        raise GateError(message)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()


def digest(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def unique_object(pairs):
    obj = {}
    for key, value in pairs:
        require(key not in obj, "duplicate JSON field")
        obj[key] = value
    return obj


def decode_json(text):
    return json.loads(text, object_pairs_hook=unique_object,
                      parse_constant=lambda _: require(False, "non-finite JSON number"))


def file_sha(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def safe_relative(name):
    p = PurePosixPath(name)
    require(name and not p.is_absolute() and ".." not in p.parts and ".git" not in p.parts,
            f"unsafe relative path: {name!r}")
    require(str(p) == name and name != ".", f"non-canonical path: {name!r}")
    return name


def inside(path, root):
    return path == root or root in path.parents


def entry(root, name):
    safe_relative(name)
    p = root / name
    require(inside(p.resolve(), root.resolve()), f"input path escapes root: {name}")
    st = p.lstat()
    if stat.S_ISLNK(st.st_mode):
        target = os.readlink(p)
        require(not os.path.isabs(target), f"absolute symlink: {name}")
        require(inside(p.resolve(), root.resolve()), f"symlink escapes input root: {name}")
        return {"path": name, "type": "symlink", "target": target}
    require(stat.S_ISREG(st.st_mode), f"unsupported input (including submodule): {name}")
    return {"path": name, "type": "file", "size": st.st_size,
            "executable": bool(st.st_mode & 0o111), "sha256": file_sha(p)}


def validate_links(root, entries):
    names = {e["path"] for e in entries}
    for e in entries:
        if e["type"] != "symlink":
            continue
        target = (root / e["path"]).resolve()
        require(target.exists(), f"broken symlink: {e['path']}")
        rel = target.relative_to(root.resolve()).as_posix()
        require(rel in names or any(n.startswith(rel + "/") for n in names),
                f"symlink target is outside frozen inputs: {e['path']}")


def tree_entries(root):
    entries = []
    for base, dirs, files in os.walk(root, followlinks=False):
        for name in list(dirs):
            p = Path(base) / name
            if p.is_symlink():
                files.append(name)
                dirs.remove(name)
        for name in files:
            entries.append(entry(root, (Path(base) / name).relative_to(root).as_posix()))
    entries.sort(key=lambda e: e["path"])
    validate_links(root, entries)
    return entries


def git(repo, *args):
    p = subprocess.run(["git", "-C", str(repo), *args], stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE, timeout=30, check=False)
    require(p.returncode == 0, "git read failed: " + p.stderr.decode(errors="replace"))
    return p.stdout


def git_inputs(repo, additions=()):
    root = Path(os.fsdecode(git(repo, "rev-parse", "--show-toplevel")).strip()).resolve()
    require(root == repo.resolve(), "--repo must name the Git root")
    require(not git(repo, "diff", "--name-only", "--diff-filter=U", "-z"), "unmerged Git paths")
    tracked = {os.fsdecode(x) for x in git(repo, "ls-files", "--cached", "-z").split(b"\0") if x}
    untracked = {os.fsdecode(x) for x in git(repo, "ls-files", "--others", "--exclude-standard", "-z").split(b"\0") if x}
    additions = {safe_relative(x) for x in additions}
    require(not untracked - additions,
            "untracked inputs must be declared with --add (or moved outside repository): "
            + repr(sorted(untracked - additions)[:10]))
    entries = []
    for name in sorted(tracked | additions):
        p = repo / name
        if not p.exists() and not p.is_symlink():
            require(name not in additions, f"declared input missing: {name}")
            continue  # a tracked working-tree deletion is part of the actual tree
        entries.append(entry(repo, name))
    validate_links(repo, entries)
    require(entries, "empty source tree")
    return entries


def git_index_inputs(repo):
    """Hash actual stage-0 blobs, never the working tree or status text."""
    root = Path(os.fsdecode(git(repo, "rev-parse", "--show-toplevel")).strip()).resolve()
    require(root == repo.resolve(), "--candidate-index must name the Git root")
    records = []
    for raw in git(repo, "ls-files", "--stage", "-z").split(b"\0"):
        if not raw:
            continue
        metadata, name = raw.split(b"\t", 1)
        mode, oid, stage = metadata.split()
        require(stage == b"0", "unmerged index cannot be accepted")
        require(mode in (b"100644", b"100755", b"120000"), "unsupported index mode")
        records.append((mode, oid, safe_relative(os.fsdecode(name))))
    entries = []
    # Batch object reads; one process per 128 entries instead of per file.
    for start in range(0, len(records), 128):
        batch = records[start:start + 128]
        out = subprocess.run(["git", "-C", str(repo), "cat-file", "--batch"],
                             input=b"".join(oid + b"\n" for _, oid, _ in batch),
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30, check=True).stdout
        offset = 0
        for mode, oid, name in batch:
            end = out.index(b"\n", offset)
            actual, kind, size = out[offset:end].split()
            require(actual == oid and kind == b"blob", "invalid index object")
            size = int(size)
            body = out[end + 1:end + 1 + size]
            require(len(body) == size, "truncated index blob")
            offset = end + 2 + size
            if mode == b"120000":
                entries.append({"path": name, "type": "symlink", "target": os.fsdecode(body)})
            else:
                entries.append({"path": name, "type": "file", "size": size,
                                "executable": mode == b"100755", "sha256": hashlib.sha256(body).hexdigest()})
    return sorted(entries, key=lambda e: e["path"])


def atomic_json(path, value):
    require(not path.exists(), f"refusing to replace receipt: {path}")
    temp = path.with_name(path.name + ".tmp")
    with temp.open("xb") as f:
        f.write(canonical(value) + b"\n")
        f.flush()
        os.fsync(f.fileno())
    os.rename(temp, path)


def seal(path, payload):
    payload = {"schema": SCHEMA, **payload}
    atomic_json(path, {**payload, "id": digest(payload)})


def receipt(path, kind):
    data = decode_json(path.read_text())
    require(isinstance(data, dict), "receipt must be a JSON object")
    identity = data.pop("id", None)
    require(data.get("schema") == SCHEMA and data.get("kind") == kind, "wrong receipt schema/kind")
    require(identity == digest(data), f"receipt digest mismatch: {path.name}")
    return {**data, "id": identity}


def copy_snapshot(src, dst, entries):
    dst.mkdir()
    for e in entries:
        out = dst / e["path"]
        out.parent.mkdir(parents=True, exist_ok=True)
        if e["type"] == "symlink":
            os.symlink(e["target"], out)
        else:
            # copyfile creates independent bytes, never a hard link to a writer's tree.
            shutil.copyfile(src / e["path"], out)
            out.chmod(0o555 if e["executable"] else 0o444)
    require(tree_entries(dst) == entries, "input changed while copying snapshot")
    for base, dirs, _ in os.walk(dst, topdown=False):
        for name in dirs:
            p = Path(base) / name
            if not p.is_symlink():
                p.chmod(0o555)
    dst.chmod(0o555)


def freeze(repo, bundle, corpus, additions=(), expected_source=None, expected_corpus=None):
    repo, bundle, corpus = map(lambda p: Path(p).resolve(), (repo, bundle, corpus))
    require(not inside(bundle, repo) and not inside(bundle, corpus), "bundle must be outside inputs")
    require(not bundle.exists(), "bundle already exists; choose a new bundle")
    head = git(repo, "rev-parse", "HEAD").decode().strip()
    source = git_inputs(repo, additions)
    if expected_source is not None:
        require(digest(source) == expected_source, "source differs from coordinator's expected source ID")
    corpus_files = tree_entries(corpus)
    require(corpus_files, "empty corpus")
    if expected_corpus is not None:
        require(digest(corpus_files) == expected_corpus, "corpus differs from coordinator's expected corpus ID")
    bundle.mkdir(parents=True)
    copy_snapshot(repo, bundle / "source", source)
    copy_snapshot(corpus, bundle / "corpus", corpus_files)
    require(git_inputs(repo, additions) == source, "source changed during freeze; discard bundle")
    require(tree_entries(corpus) == corpus_files, "corpus changed during freeze; discard bundle")
    require(git(repo, "rev-parse", "HEAD").decode().strip() == head, "HEAD moved during freeze")
    seal(bundle / "source.json", {"kind": "source", "head": head,
         "source_id": digest(source), "corpus_id": digest(corpus_files),
         "source": source, "corpus": corpus_files, "additions": sorted(additions),
         "expected_source": expected_source, "expected_corpus": expected_corpus})
    return receipt(bundle / "source.json", "source")


def check_source(bundle):
    s = receipt(bundle / "source.json", "source")
    require(s["source_id"] == digest(s["source"]) and s["corpus_id"] == digest(s["corpus"]), "bad input IDs")
    require(tree_entries(bundle / "source") == s["source"], "frozen source drift")
    require(tree_entries(bundle / "corpus") == s["corpus"], "frozen corpus drift")
    return s


@contextmanager
def exclusive(path):
    try:
        fd = os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
    except FileExistsError as e:
        raise GateError("bundle has an active/stale build lock; use another bundle") from e
    try:
        os.write(fd, str(os.getpid()).encode())
        yield
    finally:
        os.close(fd)
        path.unlink()


def _apply_environment(env, overrides):
    require(isinstance(overrides, (list, tuple)), "environment overrides must be an array")
    env = dict(env)
    for text in overrides:
        require(isinstance(text, str), "--env requires NAME=VALUE")
        k, sep, v = text.partition("=")
        require(sep and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", k) and "\0" not in v, "--env requires NAME=VALUE")
        env[k] = v
    return env


def environment(overrides=()):
    exact = {"PATH", "HOME", "USER", "TMPDIR", "TEMP", "SystemRoot", "CARGO_HOME", "RUSTUP_HOME",
             "LANG", "LANGUAGE", "TZ", "CC", "CXX", "AR", "LD", "PKG_CONFIG_PATH", "PKG_CONFIG_LIBDIR", "SOURCE_DATE_EPOCH"}
    prefixes = ("LC_", "ZW_", "ZERO_", "RUST", "CARGO_")
    # Hash the complete effective environment in receipts; redact its values there.
    env = {k: v for k, v in os.environ.items() if k in exact or k.startswith(prefixes)}
    return _apply_environment(env, overrides)


def environment_record(env):
    return {k: hashlib.sha256(v.encode()).hexdigest() for k, v in sorted(env.items())}


def resolved_argv(argv, env):
    require(isinstance(argv, list) and argv and all(isinstance(x, str) and x and "\0" not in x for x in argv), "empty/malformed command")
    exe = shutil.which(argv[0], path=env.get("PATH"))
    require(exe is not None, f"executable not found: {argv[0]}")
    return [str(Path(exe).absolute()), *argv[1:]]


def tool_record(argv, cwd=None):
    files = {}
    for index, arg in enumerate(argv[1:], 1):
        path = Path(arg)
        path = path if path.is_absolute() else (cwd or Path.cwd()) / path
        if path.is_file():
            files[str(index)] = file_sha(path)
    return {"argv": argv, "executable_sha256": file_sha(argv[0]), "argument_file_sha256": files}


def _check_timeout(timeout):
    require(type(timeout) in (int, float) and math.isfinite(timeout) and timeout > 0,
            "timeout must be a finite positive number")


def _check_expected(expected_cases, expected_keys):
    require(isinstance(expected_cases, list) and expected_cases and
            all(isinstance(x, str) and x for x in expected_cases) and
            len(set(expected_cases)) == len(expected_cases), "expected cases must be unique nonempty strings")
    if expected_keys is not None:
        require(isinstance(expected_keys, list) and expected_keys and
                all(isinstance(k, list) and len(k) == 2 and
                    all(isinstance(v, str) for v in k) and k[0] in expected_cases for k in expected_keys),
                "expected keys must be [case, subtest] pairs from expected cases")
        require(len({tuple(k) for k in expected_keys}) == len(expected_keys), "duplicate expected subtest keys")
        require({k[0] for k in expected_keys} == set(expected_cases), "expected keys must cover every expected case")


def _check_run_args(args):
    require(isinstance(args, list) and args and all(isinstance(x, str) and x and "\0" not in x for x in args), "invalid testharness arguments")
    require(args[0].startswith("testharness-"), "only testharness subcommands are supported")
    require(not any(x == flag or x.startswith(flag + "=") for x in args
                    for flag in ("--wpt-data", "--json", "--format")), "wrapper owns --wpt-data and --json")
    require(not any(x == "--filter" or x.startswith("--filter=") for x in args),
            "testharness filter is a positional argument, not --filter")
    require(not any(x == flag or x.startswith(flag + "=") for x in args for flag in ("--tap", "--junit")),
            "wrapper requires JSON output")


def validate_batch_spec(spec):
    require(isinstance(spec, dict) and set(spec) == {"legs"} and isinstance(spec["legs"], list) and spec["legs"],
            "batch spec requires a nonempty legs array")
    names, legs = set(), []
    for leg in spec["legs"]:
        require(isinstance(leg, dict) and {"name", "args", "expected_cases"} <= set(leg) and
                set(leg) <= {"name", "args", "expected_cases", "expected_keys", "env", "timeout"}, "invalid batch leg fields")
        name = leg["name"]
        require(isinstance(name, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,79}", name) and
                name not in ("batch.json", "batch-plan.json") and name not in names, "invalid or duplicate batch leg name")
        names.add(name)
        _check_run_args(leg["args"])
        _check_expected(leg["expected_cases"], leg.get("expected_keys"))
        _apply_environment({}, leg.get("env", []))
        if leg.get("timeout") is not None:
            _check_timeout(leg["timeout"])
        legs.append({"name": name, "args": leg["args"], "expected_cases": leg["expected_cases"],
                     "expected_keys": leg.get("expected_keys"), "env": leg.get("env", []), "timeout": leg.get("timeout")})
    return decode_json(canonical({"legs": legs}))  # independent copy of the approved plan


def execute(argv, cwd, env, stdout, stderr, timeout):
    _check_timeout(timeout)
    start = time.monotonic()
    with stdout.open("xb") as out, stderr.open("xb") as err:
        p = subprocess.Popen(argv, cwd=cwd, env=env, stdout=out, stderr=err, start_new_session=True)
        try:
            rc = p.wait(timeout=timeout)
        except BaseException:
            # Some guards start another process group. Kill this owned descendant
            # tree as well as our group; never kill by executable/process name.
            try:
                rows = subprocess.check_output(["ps", "-ax", "-o", "pid=,ppid="], text=True, timeout=5)
                parents = {int(x[0]): int(x[1]) for row in rows.splitlines() if len(x := row.split()) == 2}
                owned = {p.pid}
                while (added := {pid for pid, parent in parents.items() if parent in owned}) - owned:
                    owned |= added
                for pid in owned - {p.pid}:
                    try:
                        os.kill(pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            except (OSError, ValueError, subprocess.SubprocessError):
                pass
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.wait()
            raise
    return {"returncode": rc, "elapsed_seconds": round(time.monotonic() - start, 6)}


def cargo_artifact(stdout, target_dir, cargo_bin):
    """Select the actual non-test binary from Cargo's JSON message stream.

    https://doc.rust-lang.org/cargo/reference/external-tools.html#json-messages
    """
    require(isinstance(cargo_bin, str) and cargo_bin, "--cargo-bin requires a target name")
    candidates, finished = {}, False
    with stdout.open() as stream:
        for line in stream:
            if not line.lstrip().startswith("{"):
                continue  # Cargo cannot control every build tool's plain output.
            try:
                message = decode_json(line)
            except ValueError as e:
                raise GateError("malformed Cargo JSON output") from e
            require(isinstance(message, dict), "invalid Cargo message")
            reason = message.get("reason")
            require(not finished or reason not in ("build-finished", "compiler-artifact", "compiler-message", "build-script-executed"),
                    "Cargo messages appeared after build-finished")
            if reason == "build-finished":
                require(not finished and message.get("success") is True, "Cargo build-finished missing success or repeated")
                finished = True
            elif reason == "compiler-artifact":
                require(not finished, "Cargo artifact appeared after build-finished")
                target, profile = message.get("target", {}), message.get("profile", {})
                require(isinstance(target, dict) and isinstance(profile, dict), "invalid Cargo artifact metadata")
                kinds = target.get("kind", [])
                require(isinstance(kinds, list) and all(isinstance(k, str) for k in kinds), "invalid Cargo target kinds")
                if target.get("name") != cargo_bin or "bin" not in kinds or profile.get("test") is not False:
                    continue
                executable = message.get("executable")
                require(isinstance(executable, str) and executable, "matching Cargo binary has no executable")
                produced = Path(executable)
                require(produced.is_absolute(), "Cargo executable must have an absolute path")
                require(not produced.is_symlink() and inside(produced.resolve(), target_dir.resolve()), "Cargo artifact escapes private target")
                relative = produced.resolve().relative_to(target_dir.resolve()).as_posix()
                features = message.get("features", [])
                require(isinstance(features, list) and all(isinstance(f, str) for f in features), "invalid Cargo feature list")
                source_paths = {}
                for label, value in (("manifest_path", message.get("manifest_path")), ("src_path", target.get("src_path"))):
                    if value is not None:
                        require(isinstance(value, str) and Path(value).is_absolute() and
                                inside(Path(value).resolve(), (target_dir.parent / "source").resolve()), "Cargo package source escapes frozen inputs")
                        source_paths[label] = Path(value).resolve().relative_to(target_dir.parent / "source").as_posix()
                selected = {"mode": "cargo-json", "bin": cargo_bin, "executable": relative,
                            "package_id": message.get("package_id"), "profile": profile,
                            "features": features, "source_paths": source_paths}
                require(relative not in candidates or candidates[relative] == selected, "conflicting Cargo artifacts for one executable")
                candidates[relative] = selected
    require(finished, "Cargo build-finished success was not observed")
    require(len(candidates) == 1, "Cargo binary selection must identify exactly one executable")
    return next(iter(candidates.values()))


def build(bundle, artifact, command, guard, overrides=(), timeout=1800, materials=(), cargo_bin=None):
    bundle = Path(bundle).resolve()
    if cargo_bin is None:
        artifact = safe_relative(artifact or "release/zero-wpt-runner")
    with exclusive(bundle / "build.lock"):
        s = check_source(bundle)
        require(not (bundle / "build").exists() and not (bundle / "build.json").exists(),
                "one build attempt per bundle; failed attempts cannot reuse stale artifacts")
        target = bundle / "build"
        target.mkdir()
        env = environment(overrides)
        env["CARGO_TARGET_DIR"] = str(target)
        env["CARGO_INCREMENTAL"] = "0"
        # The source snapshot has no .git. This is display metadata only;
        # source_id, not this possibly dirty base commit, identifies its bytes.
        env.setdefault("ZERO_BUILD_COMMIT", s["head"])
        material_records = []
        if materials:
            (bundle / "materials").mkdir()
        for item in materials:
            key, sep, value = item.partition("=")
            require(sep and key.replace("_", "").isalnum(), "material must be ENV_NAME=FILE")
            original = Path(value).resolve(strict=True)
            require(original.is_file(), "material must be a regular file")
            frozen_material = bundle / "materials" / key
            require(not frozen_material.exists(), "duplicate material name")
            expected = file_sha(original)
            shutil.copyfile(original, frozen_material)
            frozen_material.chmod(0o444)
            require(file_sha(frozen_material) == expected == file_sha(original), "material changed while freezing")
            env[key] = str(frozen_material)
            material_records.append({"environment_variable": key, "path": "materials/" + key, "sha256": expected})
        command, guard = resolved_argv(command, env), resolved_argv(guard, env)
        # Catch common accidental escapes; the complete build recipe remains a
        # reviewed/trusted input (an arbitrary program can read any host path).
        for index, arg in enumerate(command):
            for flag, required_root in (("--manifest-path", bundle / "source"), ("--target-dir", target)):
                if arg == flag or arg.startswith(flag + "="):
                    value = command[index + 1] if arg == flag and index + 1 < len(command) else arg.partition("=")[2]
                    require(value, "missing build path option")
                    value_path = Path(value)
                    resolved = (value_path if value_path.is_absolute() else bundle / "source" / value_path).resolve()
                    require(inside(resolved, required_root.resolve()) if flag == "--manifest-path" else resolved == target,
                            f"{flag} escapes isolated build inputs/target")
        cmd_record, guard_record = tool_record(command, bundle / "source"), tool_record(guard, bundle / "source")
        versions = {}
        for name, flags in (("rustc", ["-vV"]), ("cargo", ["-Vv"])):
            found = shutil.which(name, path=env.get("PATH"))
            if found:
                result = execute(guard + [found, *flags], bundle / "source", env,
                                 bundle / (name + ".version.stdout"), bundle / (name + ".version.stderr"), min(timeout, 30))
                require(result["returncode"] == 0, "toolchain version probe failed")
                versions[name] = {"path": found, "executable_sha256": file_sha(found),
                                  "version": (bundle / (name + ".version.stdout")).read_text()}
        # Guard is required and must forward the child exit code. Its policy is caller-reviewed.
        result = execute(guard + command, bundle / "source", env,
                         bundle / "build.stdout", bundle / "build.stderr", timeout)
        require(result["returncode"] == 0, f"build failed ({result['returncode']}); no build receipt")
        check_source(bundle)
        require(tool_record(command, bundle / "source") == cmd_record and tool_record(guard, bundle / "source") == guard_record, "build tool drift")
        for material in material_records:
            require(file_sha(bundle / material["path"]) == material["sha256"], "frozen material changed during build")
        for name, info in versions.items():
            require(file_sha(info["path"]) == info["executable_sha256"], "compiler executable changed during build")
            flags = ["-vV"] if name == "rustc" else ["-Vv"]
            probe = execute(guard + [info["path"], *flags], bundle / "source", env,
                            bundle / (name + ".version.after.stdout"), bundle / (name + ".version.after.stderr"), min(timeout, 30))
            require(probe["returncode"] == 0 and (bundle / (name + ".version.after.stdout")).read_text() == info["version"],
                    "toolchain version changed during build")
        selection = cargo_artifact(bundle / "build.stdout", target, cargo_bin) if cargo_bin else {"mode": "explicit", "executable": artifact}
        produced = target / selection["executable"]
        require(inside(produced.resolve(), target.resolve()), "artifact escapes private target")
        require(produced.is_file() and not produced.is_symlink() and os.access(produced, os.X_OK),
                "declared build artifact missing, non-executable or symlink")
        expected_sha = file_sha(produced)
        bin_dir = bundle / "bin"
        bin_dir.mkdir()
        frozen = bin_dir / "zero-wpt-runner"
        shutil.copyfile(produced, frozen)
        frozen.chmod(0o555)
        require(file_sha(frozen) == expected_sha == file_sha(produced), "artifact changed during freeze")
        seal(bundle / "build.json", {"kind": "build", "source_receipt": s["id"],
             "source_id": s["source_id"], "artifact_sha256": expected_sha,
             "artifact": "bin/zero-wpt-runner", "command": cmd_record, "guard": guard_record,
             "environment": environment_record(env), "fresh_target": True,
             "materials": material_records, "toolchain": versions,
             "selection": selection,
             "stdout_sha256": file_sha(bundle / "build.stdout"),
             "stderr_sha256": file_sha(bundle / "build.stderr"), **result})
        return receipt(bundle / "build.json", "build")


def check_build(bundle, s=None):
    s = s or check_source(bundle)
    b = receipt(bundle / "build.json", "build")
    require(b["source_receipt"] == s["id"] and b["source_id"] == s["source_id"], "source/build link mismatch")
    require(b["returncode"] == 0 and b["fresh_target"] is True, "invalid build completion")
    require(b["artifact"] == "bin/zero-wpt-runner", "unexpected artifact path")
    require(file_sha(bundle / b["artifact"]) == b["artifact_sha256"], "artifact bytes drift")
    for stream in ("stdout", "stderr"):
        require(file_sha(bundle / ("build." + stream)) == b[stream + "_sha256"], "build log drift")
    for material in b["materials"]:
        safe_relative(material["path"])
        require(file_sha(bundle / material["path"]) == material["sha256"], "frozen material drift")
    selection = b["selection"]
    require(selection.get("mode") in ("explicit", "cargo-json"), "unknown artifact selection mode")
    safe_relative(selection["executable"])
    if selection["mode"] == "cargo-json":
        require(cargo_artifact(bundle / "build.stdout", bundle / "build", selection["bin"]) == selection,
                "Cargo artifact selection disagrees with build receipt")
    return b


def check_results(path, rc, expected_cases, expected_keys=None):
    require(rc in (0, 1), f"runner did not complete normally: rc={rc}")
    _check_expected(expected_cases, expected_keys)
    try:
        data = decode_json(path.read_text())
    except (ValueError, UnicodeError) as e:
        raise GateError("missing/truncated/non-JSON runner result") from e
    require(isinstance(data, list) and data, "empty/non-array WPT result")
    cases, keys, counts = [], [], {k: 0 for k in sorted(STATUSES)}
    for row in data:
        require(isinstance(row, list) and len(row) == 2 and isinstance(row[0], str)
                and isinstance(row[1], list) and row[1], "invalid/empty case row")
        cases.append(row[0])
        for test in row[1]:
            require(isinstance(test, dict) and set(test) == {"name", "status", "message"}, "invalid subtest fields")
            require(isinstance(test["name"], str) and isinstance(test["status"], str) and test["status"] in STATUSES and
                    (test["message"] is None or isinstance(test["message"], str)), "invalid subtest value")
            keys.append([row[0], test["name"]])
            counts[test["status"]] += 1
    require(len(set(cases)) == len(cases) and sorted(cases) == sorted(expected_cases), "case coverage differs from independent plan")
    require(len({tuple(k) for k in keys}) == len(keys), "duplicate case/subtest keys")
    if expected_keys is not None:
        require(isinstance(expected_keys, list) and sorted(keys) == sorted(expected_keys), "subtest coverage differs from plan")
    all_pass = sum(counts.values()) == counts["Pass"]
    require(rc == (0 if all_pass else 1), "exit status disagrees with WPT statuses")
    return {"counts": counts, "case_count": len(cases), "key_set_sha256": digest(sorted(keys)),
            "all_pass": all_pass, "complete": not counts["Timeout"] and not counts["NotRun"],
            "case_coverage_checked": True, "subtest_coverage_checked": expected_keys is not None,
            "acceptance": "NOT_ASSESSED"}


def child_supervisor(exit_path, nonce, command):
    """Run inside the existing guard; preserve signal return codes the guard loses."""
    before = file_sha(command[0])
    child = subprocess.Popen(command)
    rc = child.wait()
    seal(Path(exit_path), {"kind": "child", "nonce": nonce, "command": command,
         "artifact_sha256": before, "artifact_after_sha256": file_sha(command[0]), "returncode": rc})
    return 0 if rc == 0 else 1


def check_child(run_dir, plan):
    child = receipt(run_dir / "child.json", "child")
    require(child["nonce"] == plan["nonce"] and child["command"] == plan["command"], "child exit receipt belongs to another run")
    require(child["artifact_sha256"] == child["artifact_after_sha256"] == plan["artifact_sha256"], "child artifact identity mismatch")
    require(child["returncode"] in (0, 1), f"actual runner did not exit normally: {child['returncode']}")
    require(file_sha(run_dir / "supervisor.py") == plan["supervisor_sha256"], "supervisor drift")
    return child


def _run_leg(bundle, run_dir, args, guard, expected_cases, expected_keys, env, timeout, s, b, batch=None, approved_guard=None):
    """Execute one leg; the owning public entry point seals it after input checks."""
    require(not inside(run_dir, bundle / "source") and not inside(run_dir, bundle / "corpus"), "run directory inside inputs")
    run_dir.mkdir(parents=True, exist_ok=False)
    # A separate executable copy prevents path replacement in another run/build from selecting new bytes.
    executable = run_dir / "runner"
    shutil.copyfile(bundle / b["artifact"], executable)
    executable.chmod(0o555)
    require(file_sha(executable) == b["artifact_sha256"], "run copy digest mismatch")
    guard = resolved_argv(guard, env)
    guard_record = tool_record(guard, bundle / "source")
    require(approved_guard is None or guard_record == approved_guard, "batch guard changed before leg execution")
    command = [str(executable), *args, "--wpt-data", str(bundle / "corpus"), "--json"]
    supervisor = run_dir / "supervisor.py"
    shutil.copyfile(Path(__file__).resolve(), supervisor)
    supervisor.chmod(0o444)
    nonce = uuid.uuid4().hex
    plan = {"kind": "plan", "build_receipt": b["id"], "source_id": s["source_id"],
            "artifact_sha256": b["artifact_sha256"], "corpus_id": s["corpus_id"],
            "args": args, "command": command, "guard": guard_record,
            "environment": environment_record(env), "expected_cases": expected_cases,
            "expected_keys": expected_keys, "outer_timeout": timeout, "nonce": nonce,
            "supervisor_sha256": file_sha(supervisor), "python_sha256": file_sha(sys.executable), "batch": batch}
    seal(run_dir / "plan.json", plan)
    plan_id = receipt(run_dir / "plan.json", "plan")["id"]
    supervised = [sys.executable, str(supervisor), "_child", str(run_dir / "child.json"), nonce, *command]
    result = execute(guard + supervised, bundle / "source", env,
                     run_dir / "results.json", run_dir / "runner.stderr", timeout)
    require(file_sha(executable) == b["artifact_sha256"], "executed copy drift")
    require(tool_record(guard, bundle / "source") == guard_record, "run guard drift")
    require(file_sha(sys.executable) == plan["python_sha256"], "supervisor interpreter changed during execution")
    require(result["returncode"] in (0, 1), f"guard did not complete normally: rc={result['returncode']}")
    child = check_child(run_dir, plan)
    require(result["returncode"] == child["returncode"], "guard and child status disagree")
    summary = check_results(run_dir / "results.json", child["returncode"], expected_cases, expected_keys)
    require(receipt(run_dir / "plan.json", "plan")["id"] == plan_id, "run plan changed during execution")
    return {"kind": "run", "plan_receipt": plan_id,
         "build_receipt": b["id"], "result_sha256": file_sha(run_dir / "results.json"),
         "stderr_sha256": file_sha(run_dir / "runner.stderr"), "child_receipt": child["id"], "summary": summary, **result}


def _verify_leg(bundle, run_dir, s, b, expected_batch=None):
    p, r = receipt(run_dir / "plan.json", "plan"), receipt(run_dir / "run.json", "run")
    require(p.get("batch") == expected_batch, "run belongs to a different or incomplete batch")
    require(p["build_receipt"] == b["id"] == r["build_receipt"] and r["plan_receipt"] == p["id"], "run/build/plan link mismatch")
    require(p["source_id"] == s["source_id"] and p["corpus_id"] == s["corpus_id"] and
            p["artifact_sha256"] == b["artifact_sha256"], "run identities mismatch")
    require(file_sha(run_dir / "runner") == b["artifact_sha256"], "executed artifact drift")
    require(file_sha(run_dir / "results.json") == r["result_sha256"], "result bytes drift")
    require(file_sha(run_dir / "runner.stderr") == r["stderr_sha256"], "run stderr drift")
    child = check_child(run_dir, p)
    require(child["id"] == r["child_receipt"] and child["returncode"] == r["returncode"], "child completion mismatch")
    summary = check_results(run_dir / "results.json", r["returncode"], p["expected_cases"], p["expected_keys"])
    require(summary == r["summary"], "summary mismatch")
    return summary


def _check_candidates(s, candidate, candidate_index):
    if candidate is not None:
        require(git_inputs(Path(candidate).resolve(), s["additions"]) == s["source"], "candidate source differs from tested snapshot")
    if candidate_index is not None:
        require(git_index_inputs(Path(candidate_index).resolve()) == s["source"], "candidate index differs from tested snapshot")


def _check_boundary(bundle, s, b):
    require(check_source(bundle)["id"] == s["id"], "source/corpus receipt changed during batch")
    require(check_build(bundle, s)["id"] == b["id"], "build receipt changed during batch")


def run(bundle, run_dir, args, guard, expected_cases, expected_keys=None, overrides=(), timeout=1000):
    bundle, run_dir = Path(bundle).resolve(), Path(run_dir).resolve()
    _check_run_args(args)
    _check_expected(expected_cases, expected_keys)
    _check_timeout(timeout)
    env = environment(overrides)
    resolved_argv(guard, env)
    s = check_source(bundle)
    b = check_build(bundle, s)
    pending = _run_leg(bundle, run_dir, args, guard, expected_cases, expected_keys, env, timeout, s, b)
    _check_boundary(bundle, s, b)
    seal(run_dir / "run.json", pending)
    return {"binding": "BOUND", **pending["summary"]}


def verify(bundle, run_dir, candidate=None, candidate_index=None):
    bundle, run_dir = Path(bundle).resolve(), Path(run_dir).resolve()
    plan = receipt(run_dir / "plan.json", "plan")
    if plan.get("batch") is not None:
        # A successful early leg cannot escape a failed/incomplete battery.
        batch = verify_batch(bundle, run_dir.parent, candidate, candidate_index)
        require(plan["batch"]["leg"] == run_dir.name, "batch leg directory/name mismatch")
        return {**batch, "selected_leg": {"name": run_dir.name, "summary": batch["legs"][run_dir.name]}}
    s = check_source(bundle)
    b = check_build(bundle, s)
    summary = _verify_leg(bundle, run_dir, s, b)
    _check_candidates(s, candidate, candidate_index)
    return {"binding": "BOUND", "source_id": s["source_id"], "artifact_sha256": b["artifact_sha256"],
            "candidate_checked": candidate is not None, "candidate_index_checked": candidate_index is not None, **summary}


def _batch_summary(legs):
    return {"leg_count": len(legs), "complete": all(x["complete"] for x in legs.values()),
            "all_pass": all(x["all_pass"] for x in legs.values()),
            "case_coverage_checked": True,
            "subtest_coverage_checked": all(x["subtest_coverage_checked"] for x in legs.values()),
            "acceptance": "NOT_ASSESSED", "legs": legs}


def _batch_layout(batch_dir, names, completed):
    expected = set(names) | {"batch-plan.json"} | ({"batch.json"} if completed else set())
    require({p.name for p in batch_dir.iterdir()} == expected, "batch directory differs from exact planned leg set")
    require(all((batch_dir / name).is_dir() and not (batch_dir / name).is_symlink() for name in names),
            "batch legs must be private directories")


def run_batch(bundle, batch_dir, spec, guard, overrides=(), timeout=1000):
    bundle, batch_dir = Path(bundle).resolve(), Path(batch_dir).resolve()
    spec = validate_batch_spec(spec)
    _check_timeout(timeout)
    base_env = environment(overrides)
    # Validate every leg and guard before starting the first subprocess.
    guards = {leg["name"]: tool_record(resolved_argv(guard, _apply_environment(base_env, leg["env"])), bundle / "source")
              for leg in spec["legs"]}
    require(not inside(batch_dir, bundle / "source") and not inside(batch_dir, bundle / "corpus"), "batch directory inside inputs")
    s = check_source(bundle)
    b = check_build(bundle, s)
    batch_dir.mkdir(parents=True, exist_ok=False)
    seal(batch_dir / "batch-plan.json", {"kind": "batch-plan", "spec": spec, "spec_id": digest(spec),
         "source_receipt": s["id"], "build_receipt": b["id"], "guard": guard, "guards": guards,
         "environment": environment_record(base_env), "outer_timeout": timeout, "nonce": uuid.uuid4().hex})
    plan_id = receipt(batch_dir / "batch-plan.json", "batch-plan")["id"]
    pending = {}
    for leg in spec["legs"]:
        name = leg["name"]
        pending[name] = _run_leg(bundle, batch_dir / name, leg["args"], guard,
                                 leg["expected_cases"], leg["expected_keys"],
                                 _apply_environment(base_env, leg["env"]), leg["timeout"] or timeout,
                                 s, b, {"plan_receipt": plan_id, "leg": name}, guards[name])
    _check_boundary(bundle, s, b)
    require(all(tool_record(record["argv"], bundle / "source") == record for record in guards.values()),
            "batch guard changed before completion")
    require(receipt(batch_dir / "batch-plan.json", "batch-plan")["id"] == plan_id, "batch plan changed during execution")
    _batch_layout(batch_dir, pending, completed=False)
    # No per-leg completion receipt exists until every leg and the final input
    # check succeed. A crash while publishing still leaves no complete batch.
    links, summaries = {}, {}
    for name, payload in pending.items():
        seal(batch_dir / name / "run.json", payload)
        links[name] = receipt(batch_dir / name / "run.json", "run")["id"]
        summaries[name] = _verify_leg(bundle, batch_dir / name, s, b, {"plan_receipt": plan_id, "leg": name})
    summary = _batch_summary(summaries)
    seal(batch_dir / "batch.json", {"kind": "batch", "plan_receipt": plan_id,
         "source_receipt": s["id"], "build_receipt": b["id"], "spec_id": digest(spec),
         "runs": links, "summary": summary})
    return {"binding": "BOUND", "batch_receipt": receipt(batch_dir / "batch.json", "batch")["id"], **summary}


def verify_batch(bundle, batch_dir, candidate=None, candidate_index=None, spec=None):
    bundle, batch_dir = Path(bundle).resolve(), Path(batch_dir).resolve()
    plan = receipt(batch_dir / "batch-plan.json", "batch-plan")
    batch = receipt(batch_dir / "batch.json", "batch")
    approved = validate_batch_spec(plan["spec"])
    require(approved == plan["spec"] and plan["spec_id"] == digest(approved) == batch["spec_id"], "batch spec digest mismatch")
    if spec is not None:
        require(validate_batch_spec(spec) == approved, "batch differs from the supplied expected spec")
    names = [leg["name"] for leg in approved["legs"]]
    require(isinstance(batch["runs"], dict) and set(batch["runs"]) == set(names), "batch receipt leg set mismatch")
    require(isinstance(plan["guards"], dict) and set(plan["guards"]) == set(names), "batch guard set mismatch")
    _batch_layout(batch_dir, names, completed=True)
    s = check_source(bundle)
    b = check_build(bundle, s)
    require(plan["id"] == batch["plan_receipt"] and plan["source_receipt"] == batch["source_receipt"] == s["id"] and
            plan["build_receipt"] == batch["build_receipt"] == b["id"], "batch/source/build link mismatch")
    summaries = {}
    for leg in approved["legs"]:
        name, directory = leg["name"], batch_dir / leg["name"]
        p, r = receipt(directory / "plan.json", "plan"), receipt(directory / "run.json", "run")
        require(r["id"] == batch["runs"][name], "batch references a different run receipt")
        require(p["args"] == leg["args"] and p["expected_cases"] == leg["expected_cases"] and
                p["expected_keys"] == leg["expected_keys"] and p["outer_timeout"] == (leg["timeout"] or plan["outer_timeout"]),
                "leg plan differs from approved batch spec")
        expected_env = dict(plan["environment"])
        expected_env.update(environment_record(_apply_environment({}, leg["env"])))
        require(p["environment"] == expected_env, "leg environment differs from approved batch spec")
        require(p["guard"] == plan["guards"][name], "leg guard differs from approved batch plan")
        summaries[name] = _verify_leg(bundle, directory, s, b, {"plan_receipt": plan["id"], "leg": name})
    summary = _batch_summary(summaries)
    require(summary == batch["summary"], "batch summary mismatch")
    _check_boundary(bundle, s, b)
    _check_candidates(s, candidate, candidate_index)
    return {"binding": "BOUND", "source_id": s["source_id"], "artifact_sha256": b["artifact_sha256"],
            "candidate_checked": candidate is not None, "candidate_index_checked": candidate_index is not None,
            "batch_receipt": batch["id"], **summary}


def main(argv=None):
    raw = list(sys.argv[1:] if argv is None else argv)
    if raw[:1] == ["_child"]:
        return child_supervisor(raw[1], raw[2], raw[3:])
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    f = commands.add_parser("freeze")
    f.add_argument("repo"); f.add_argument("bundle"); f.add_argument("--corpus", required=True)
    f.add_argument("--add", action="append", default=[])
    f.add_argument("--expected-source")
    f.add_argument("--expected-corpus")
    i = commands.add_parser("inspect")
    i.add_argument("repo"); i.add_argument("--add", action="append", default=[])
    i.add_argument("--corpus")
    b = commands.add_parser("build")
    b.add_argument("bundle")
    selection = b.add_mutually_exclusive_group()
    selection.add_argument("--artifact", help="explicit artifact relative to the private build directory")
    selection.add_argument("--cargo-bin", help="select this non-test binary from Cargo JSON output")
    b.add_argument("--material-env", action="append", default=[])
    r = commands.add_parser("run")
    r.add_argument("bundle"); r.add_argument("run_dir")
    r.add_argument("--expected-cases", required=True); r.add_argument("--expected-keys")
    rb = commands.add_parser("run-batch")
    rb.add_argument("bundle"); rb.add_argument("batch_dir"); rb.add_argument("--spec", required=True)
    for p in (b, r, rb):
        p.add_argument("--guard-json", required=True, help="nonempty JSON argv prefix, ending in -- when guard needs it")
        p.add_argument("--env", action="append", default=[])
        p.add_argument("--timeout", type=float, default=1800)
    v = commands.add_parser("verify")
    v.add_argument("bundle"); v.add_argument("run_dir")
    vb = commands.add_parser("verify-batch")
    vb.add_argument("bundle"); vb.add_argument("batch_dir"); vb.add_argument("--spec")
    for p in (v, vb):
        p.add_argument("--candidate"); p.add_argument("--candidate-index")
        p.add_argument("--require-complete", action="store_true")
        p.add_argument("--require-subtest-coverage", action="store_true")
        p.add_argument("--require-candidate-index", action="store_true")
    split = raw.index("--") if "--" in raw else len(raw)
    cmd = raw[split + 1:]
    a = parser.parse_args(raw[:split])
    try:
        require(a.action in ("build", "run") or not cmd, "unexpected command after --")
        if a.action == "freeze":
            out = freeze(a.repo, a.bundle, a.corpus, a.add, a.expected_source, a.expected_corpus)
            out = {k: out[k] for k in ("id", "source_id", "corpus_id")}
        elif a.action == "inspect":
            out = {"source_id": digest(git_inputs(Path(a.repo).absolute(), a.add))}
            if a.corpus:
                out["corpus_id"] = digest(tree_entries(Path(a.corpus).resolve()))
        elif a.action in ("build", "run", "run-batch"):
            guard = decode_json(a.guard_json)
            if a.action == "build":
                out = build(a.bundle, a.artifact, cmd, guard, a.env, a.timeout, a.material_env, a.cargo_bin)
                out = {k: out[k] for k in ("id", "source_id", "artifact_sha256", "selection")}
            elif a.action == "run":
                cases = decode_json(Path(a.expected_cases).read_text())
                keys = decode_json(Path(a.expected_keys).read_text()) if a.expected_keys else None
                out = run(a.bundle, a.run_dir, cmd, guard, cases, keys, a.env, a.timeout)
            else:
                out = run_batch(a.bundle, a.batch_dir, decode_json(Path(a.spec).read_text()), guard, a.env, a.timeout)
        else:
            if a.action == "verify":
                out = verify(a.bundle, a.run_dir, a.candidate, a.candidate_index)
            else:
                spec = decode_json(Path(a.spec).read_text()) if a.spec else None
                out = verify_batch(a.bundle, a.batch_dir, a.candidate, a.candidate_index, spec)
            require(not a.require_complete or out["complete"], "incomplete WPT execution")
            require(not a.require_subtest_coverage or out["subtest_coverage_checked"], "subtest coverage not checked")
            require(not a.require_candidate_index or out["candidate_index_checked"], "candidate index not checked")
        print(json.dumps(out, indent=2, sort_keys=True))
        return 0
    except (GateError, OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as e:
        print("INVALID: " + str(e), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
