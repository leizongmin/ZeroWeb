#!/usr/bin/env python3
"""Behavioral regressions for source/artifact/result binding, no ZeroWeb build.

The integration fixture compiles a tiny executable script from part06.js bytes.
It exercises real Git reads, subprocesses, freeze, artifact copies and receipts.
Run under the repository's prebuilt resource guard. BINDING_TEST_GUARD_JSON
can select another reviewed guard for environments without Rust.
"""
import concurrent.futures
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import zeroweb_binding_gate as gate

HERE = Path(__file__).resolve().parent
CASES = ["dom/probe.html"]
KEYS = [[CASES[0], "importNode receiver"]]

BUILDER = r'''import json, os, pathlib, sys
target = pathlib.Path(os.environ['CARGO_TARGET_DIR']) / 'release' / 'zero-wpt-runner'
target.parent.mkdir(parents=True)
source = pathlib.Path('part06.js').read_text()
status = 'Pass' if 'hunk3' in source else 'Fail'
mode = sys.argv[1] if len(sys.argv) > 1 else 'normal'
if mode.startswith('cargo-'):
    target = pathlib.Path(os.environ['CARGO_TARGET_DIR']) / 'custom' / 'zero-wpt-runner'
    target.parent.mkdir(parents=True)
data = json.dumps([['dom/probe.html', [{'name':'importNode receiver', 'status':status, 'message':None}]]])
rc = 0 if status == 'Pass' else 1
if mode == 'empty': data, rc = '[]', 0
if mode == 'malformed': data, rc = '[', 0
if mode == 'killed': rc = 124
if mode == 'missing-harness':
    data, rc = json.dumps([['resources/testharness.js',[{'name':'load testharness.js','status':'Fail','message':'missing'}]]]), 1
program = '#!' + sys.executable + '\nimport sys\nprint(' + repr(data) + ')\nsys.exit(' + str(rc) + ')\n'
if mode == 'batch-controls':
    program = '#!' + sys.executable + '\nimport os, pathlib, sys\n'
    program += "if os.environ.get('ZW_BINDING_BREAK_RESULT'):\n    print('[]')\n    sys.exit(0)\n"
    program += "if os.environ.get('ZW_BINDING_MUTATE_CORPUS'):\n    p = pathlib.Path(sys.argv[sys.argv.index('--wpt-data') + 1]) / 'test.html'\n    p.chmod(0o644)\n    p.write_text('changed during batch')\n"
    timed_out = json.dumps([['dom/probe.html', [{'name': 'importNode receiver', 'status': 'Timeout', 'message': None}]]])
    program += "if os.environ.get('ZW_BINDING_TIMEOUT'):\n    print(" + repr(timed_out) + ")\n    sys.exit(1)\n"
    program += 'print(' + repr(data) + ')\nsys.exit(' + str(rc) + ')\n'
if mode == 'signal-after-json':
    program = '#!' + sys.executable + '\nimport os, signal\nprint(' + repr(data) + ', flush=True)\nos.kill(os.getpid(), signal.SIGTERM)\n'
target.write_text(program)
target.chmod(0o755)
if mode == 'failed-build': sys.exit(1)
if mode.startswith('cargo-'):
    artifact = {'reason': 'compiler-artifact', 'package_id': 'path+file:///fixture#zero-wpt-runner@0.1.0',
                'target': {'name': 'zero-wpt-runner', 'kind': ['bin']},
                'profile': {'test': False}, 'executable': str(target)}
    if mode == 'cargo-outside':
        outside = target.parent.parent.parent / 'outside-runner'
        outside.write_text(program)
        outside.chmod(0o755)
        artifact['executable'] = str(outside)
    if mode == 'cargo-test-profile': artifact['profile']['test'] = True
    if mode == 'cargo-wrong-target': artifact['target']['name'] = 'zero-browser'
    print(json.dumps(artifact))
    if mode == 'cargo-duplicate': print(json.dumps(artifact))
    if mode == 'cargo-ambiguous':
        alternate = target.with_name('second-runner')
        alternate.write_text(program)
        alternate.chmod(0o755)
        artifact['executable'] = str(alternate)
        print(json.dumps(artifact))
    if mode == 'cargo-invalid-json': print('{broken')
    if mode != 'cargo-no-finished':
        print(json.dumps({'reason': 'build-finished', 'success': mode != 'cargo-false-finished'}))
    if mode == 'cargo-duplicate-finished': print(json.dumps({'reason': 'build-finished', 'success': True}))
    if mode == 'cargo-after-finished': print(json.dumps({'reason': 'compiler-message', 'message': {}}))
'''


def mutable(path, text):
    path.chmod(0o755 if os.access(path, os.X_OK) else 0o644)
    path.write_text(text)


class BindingRegression(unittest.TestCase):
    def setUp(self):
        self.temp = Path(tempfile.mkdtemp(prefix="binding-gate-"))
        self.repo, self.corpus, self.bundle = self.temp / "repo", self.temp / "corpus", self.temp / "bundle"
        self.repo.mkdir(); self.corpus.mkdir()
        (self.repo / "part06.js").write_text("hunk1 hunk2\n")
        (self.repo / "build.py").write_text(BUILDER)
        (self.corpus / "test.html").write_text("<p>fixture</p>\n")
        self.git("init", "-q")
        self.git("add", ".")
        self.git("-c", "user.name=Binding Fixture", "-c", "user.email=binding@example.invalid", "commit", "-qm", "fixture")
        default_guard = [str(HERE.parent / "target/test-guard"), "--time-limit", "10",
                         "--per-proc-mem", "1", "--total-mem", "2", "--"]
        self.guard = json.loads(os.environ.get("BINDING_TEST_GUARD_JSON") or json.dumps(default_guard))

    def tearDown(self):
        for base, dirs, _ in os.walk(self.temp, followlinks=False):
            Path(base).chmod(0o755)
            for name in dirs:
                p = Path(base) / name
                if not p.is_symlink():
                    p.chmod(0o755)
        shutil.rmtree(self.temp)

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.repo), *args], stderr=subprocess.DEVNULL)

    def cli(self, args):
        with contextlib.redirect_stdout(io.StringIO()) as out, contextlib.redirect_stderr(io.StringIO()) as err:
            code = gate.main(args)
        if code == 0:
            self.assertIsInstance(json.loads(out.getvalue()), dict)
        else:
            self.assertIn("INVALID:", err.getvalue())
        return code

    def prepare(self, mode="normal"):
        gate.freeze(self.repo, self.bundle, self.corpus)
        gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py", mode], self.guard, timeout=15)

    def run_case(self, name="run"):
        return gate.run(self.bundle, self.temp / name, ["testharness-dom"], self.guard, CASES, timeout=15)

    def test_rc1_is_valid_bound_red_evidence(self):
        self.prepare()
        out = self.run_case()
        self.assertEqual(out["binding"], "BOUND")
        self.assertFalse(out["all_pass"])
        self.assertEqual(out["counts"]["Fail"], 1)
        self.assertTrue(gate.verify(self.bundle, self.temp / "run", self.repo)["candidate_checked"])

    def test_late_third_hunk_same_mtime_and_same_git_status_is_rejected(self):
        p = self.repo / "part06.js"
        p.write_text("hunk1 hunk2 revision\n")
        status = self.git("status", "--porcelain")
        old = p.stat()
        self.prepare(); self.run_case()
        p.write_text("hunk1 hunk2 hunk3\n")
        os.utime(p, ns=(old.st_atime_ns, old.st_mtime_ns))
        self.assertEqual(status, self.git("status", "--porcelain"))
        with self.assertRaisesRegex(gate.GateError, "candidate source differs"):
            gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_complete_candidate_rebuild_contains_third_hunk(self):
        (self.repo / "part06.js").write_text("hunk1 hunk2 hunk3\n")
        self.prepare(); out = self.run_case()
        self.assertTrue(out["all_pass"])
        self.assertTrue(gate.verify(self.bundle, self.temp / "run", self.repo)["all_pass"])

    def test_expected_source_rejects_partial_snapshot_before_build(self):
        (self.repo / "part06.js").write_text("hunk1 hunk2 hunk3\n")
        expected = gate.digest(gate.git_inputs(self.repo))
        (self.repo / "part06.js").write_text("hunk1 hunk2\n")
        with self.assertRaisesRegex(gate.GateError, "coordinator"):
            gate.freeze(self.repo, self.bundle, self.corpus, expected_source=expected)

    def test_expected_corpus_rejects_changed_workload(self):
        expected = gate.digest(gate.tree_entries(self.corpus))
        (self.corpus / "test.html").write_text("changed workload")
        with self.assertRaisesRegex(gate.GateError, "expected corpus"):
            gate.freeze(self.repo, self.bundle, self.corpus, expected_corpus=expected)

    def test_source_freeze_does_not_mutate_git_state(self):
        before = self.git("status", "--porcelain")
        gate.freeze(self.repo, self.bundle, self.corpus)
        self.assertEqual(before, self.git("status", "--porcelain"))

    def test_failed_build_cannot_seal_or_reuse_leftover_artifact(self):
        gate.freeze(self.repo, self.bundle, self.corpus)
        with self.assertRaisesRegex(gate.GateError, "build failed"):
            gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py", "failed-build"], self.guard, timeout=15)
        self.assertTrue((self.bundle / "build/release/zero-wpt-runner").exists())
        self.assertFalse((self.bundle / "build.json").exists())
        with self.assertRaisesRegex(gate.GateError, "one build attempt"):
            gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py"], self.guard, timeout=15)

    def test_stale_target_is_rejected_before_build(self):
        gate.freeze(self.repo, self.bundle, self.corpus)
        (self.bundle / "build").mkdir()
        with self.assertRaisesRegex(gate.GateError, "one build attempt"):
            gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py"], self.guard)

    def test_artifact_substitution_is_rejected(self):
        self.prepare(); self.run_case()
        p = self.bundle / "bin/zero-wpt-runner"
        mutable(p, p.read_text() + "# stale replacement\n")
        with self.assertRaisesRegex(gate.GateError, "artifact bytes drift"):
            gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_result_edit_is_rejected_even_valid_json(self):
        self.prepare(); self.run_case()
        p = self.temp / "run/results.json"
        p.write_text(p.read_text().replace('"Fail"', '"Pass"'))
        with self.assertRaisesRegex(gate.GateError, "result bytes drift"):
            gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_replaced_run_executable_is_rejected(self):
        self.prepare(); self.run_case()
        p = self.temp / "run/runner"
        mutable(p, p.read_text() + "# changed\n")
        with self.assertRaisesRegex(gate.GateError, "executed artifact drift"):
            gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_frozen_corpus_drift_is_rejected(self):
        self.prepare(); self.run_case()
        mutable(self.bundle / "corpus/test.html", "changed")
        with self.assertRaisesRegex(gate.GateError, "frozen corpus drift"):
            gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_original_source_and_corpus_aba_do_not_change_frozen_execution(self):
        self.prepare()
        p, c = self.repo / "part06.js", self.corpus / "test.html"
        old_p, old_c = p.read_bytes(), c.read_bytes()
        p.write_text("hunk3"); c.write_text("changed")
        out = self.run_case()
        p.write_bytes(old_p); c.write_bytes(old_c)
        self.assertEqual(out["counts"]["Fail"], 1)
        gate.verify(self.bundle, self.temp / "run", self.repo)

    def test_empty_json_does_not_create_completion_receipt(self):
        self.prepare("empty")
        with self.assertRaisesRegex(gate.GateError, "empty/non-array"):
            self.run_case()
        self.assertFalse((self.temp / "run/run.json").exists())

    def test_malformed_json_does_not_create_completion_receipt(self):
        self.prepare("malformed")
        with self.assertRaisesRegex(gate.GateError, "non-JSON"):
            self.run_case()
        self.assertFalse((self.temp / "run/run.json").exists())

    def test_outer_guard_failure_rejects_even_complete_json(self):
        self.prepare("killed")
        with self.assertRaisesRegex(gate.GateError, "124"):
            self.run_case()

    def test_signal_after_complete_red_json_is_rejected(self):
        self.prepare("signal-after-json")
        with self.assertRaisesRegex(gate.GateError, "actual runner did not exit normally: -15"):
            self.run_case()
        self.assertFalse((self.temp / "run/run.json").exists())

    def test_stale_index_is_rejected_even_when_working_tree_matches(self):
        (self.repo / "part06.js").write_text("hunk1 hunk2 hunk3\n")
        self.prepare(); self.run_case()
        gate.verify(self.bundle, self.temp / "run", candidate=self.repo)
        with self.assertRaisesRegex(gate.GateError, "candidate index differs"):
            gate.verify(self.bundle, self.temp / "run", candidate_index=self.repo)
        self.git("add", "part06.js")
        self.assertTrue(gate.verify(self.bundle, self.temp / "run", candidate_index=self.repo)["candidate_index_checked"])

    def test_duplicate_json_fields_are_rejected(self):
        p = self.temp / "case.json"
        p.write_text('[["dom/probe.html",[{"name":"x","status":"Fail","status":"Pass","message":null}]]]')
        with self.assertRaisesRegex(gate.GateError, "duplicate JSON field"):
            gate.check_results(p, 0, CASES)

    def test_material_is_copied_and_its_digest_is_verified(self):
        material = self.temp / "external.a"
        material.write_bytes(b"external archive bytes")
        gate.freeze(self.repo, self.bundle, self.corpus)
        b = gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py"], self.guard,
                       timeout=15, materials=["RUSTY_V8_ARCHIVE=" + str(material)])
        self.assertEqual(len(b["materials"]), 1)
        material.write_bytes(b"original changed after snapshot")
        gate.check_build(self.bundle)
        mutable(self.bundle / "materials/RUSTY_V8_ARCHIVE", "frozen bytes changed")
        with self.assertRaisesRegex(gate.GateError, "frozen material drift"):
            gate.check_build(self.bundle)

    def test_empty_guard_is_rejected(self):
        gate.freeze(self.repo, self.bundle, self.corpus)
        with self.assertRaisesRegex(gate.GateError, "empty/malformed command"):
            gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py"], [])

    def test_interpreted_guard_script_drift_is_rejected(self):
        self.prepare()
        wrapper = self.temp / "guard-wrapper.py"
        wrapper.write_text(
            "import pathlib, subprocess, sys\n"
            f"code = subprocess.call({self.guard!r} + sys.argv[1:])\n"
            "with pathlib.Path(__file__).open('a') as stream: stream.write('# changed\\n')\n"
            "sys.exit(code)\n"
        )
        with self.assertRaisesRegex(gate.GateError, "guard drift"):
            gate.run(self.bundle, self.temp / "run", ["testharness-dom"],
                     [sys.executable, str(wrapper)], CASES, timeout=15)
        self.assertFalse((self.temp / "run/run.json").exists())

    def test_manifest_path_cannot_point_to_live_repository(self):
        gate.freeze(self.repo, self.bundle, self.corpus)
        with self.assertRaisesRegex(gate.GateError, "manifest-path.*escapes"):
            gate.build(self.bundle, "release/zero-wpt-runner", [sys.executable, "build.py", "--manifest-path", str(self.repo / "Cargo.toml")], self.guard)

    def test_candidate_index_requires_repository_root(self):
        sub = self.repo / "subdirectory"
        sub.mkdir()
        with self.assertRaisesRegex(gate.GateError, "must name the Git root"):
            gate.git_index_inputs(sub)

    def test_missing_harness_fake_failure_is_not_coverage(self):
        self.prepare("missing-harness")
        with self.assertRaisesRegex(gate.GateError, "case coverage"):
            self.run_case()

    def test_concurrent_runs_use_unique_outputs(self):
        self.prepare()
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(self.run_case, ["run-a", "run-b"]))
        self.assertEqual([r["binding"] for r in results], ["BOUND", "BOUND"])
        for name in ("run-a", "run-b"):
            gate.verify(self.bundle, self.temp / name, self.repo)
        with self.assertRaises(FileExistsError):
            self.run_case("run-a")

    def test_internal_timeout_is_bound_but_incomplete(self):
        p = self.temp / "case.json"
        p.write_text(json.dumps([[CASES[0], [{"name": "pending", "status": "Timeout", "message": None}]]]))
        out = gate.check_results(p, 1, CASES)
        self.assertFalse(out["complete"])
        self.assertFalse(out["all_pass"])

    def test_untracked_input_requires_explicit_add(self):
        (self.repo / "extra.js").write_text("input")
        with self.assertRaisesRegex(gate.GateError, "untracked inputs"):
            gate.freeze(self.repo, self.bundle, self.corpus)
        gate.freeze(self.repo, self.bundle, self.corpus, additions=["extra.js"])
        self.git("add", "extra.js")
        self.assertEqual(gate.git_inputs(self.repo, ["extra.js"]), gate.check_source(self.bundle)["source"])

    def test_ignored_input_can_be_explicitly_bound(self):
        (self.repo / ".gitignore").write_text("generated.js\n")
        self.git("add", ".gitignore")
        (self.repo / "generated.js").write_text("input")
        gate.freeze(self.repo, self.bundle, self.corpus, additions=["generated.js"])
        self.assertTrue((self.bundle / "source/generated.js").exists())

    def test_internal_file_and_directory_symlinks_are_bound(self):
        (self.repo / "assets").mkdir()
        (self.repo / "assets/input.js").write_text("asset")
        (self.repo / "alias.js").symlink_to("part06.js")
        (self.repo / "asset-alias").symlink_to("assets", target_is_directory=True)
        self.git("add", ".")
        gate.freeze(self.repo, self.bundle, self.corpus)
        self.assertTrue((self.bundle / "source/alias.js").is_symlink())
        self.assertEqual((self.bundle / "source/asset-alias/input.js").read_text(), "asset")
        gate.check_source(self.bundle)

    def test_external_symlink_is_rejected(self):
        (self.repo / "external").symlink_to("../corpus/test.html")
        self.git("add", "external")
        with self.assertRaisesRegex(gate.GateError, "escapes"):
            gate.freeze(self.repo, self.bundle, self.corpus)

    def test_subtest_coverage_can_be_pinned(self):
        p = self.temp / "case.json"
        p.write_text(json.dumps([[CASES[0], [{"name": "only one", "status": "Pass", "message": None}]]]))
        with self.assertRaisesRegex(gate.GateError, "subtest coverage"):
            gate.check_results(p, 0, CASES, [[CASES[0], "only one"], [CASES[0], "missing"]])

    def test_cli_options_are_parsed_before_command_separator(self):
        self.assertEqual(self.cli(["freeze", str(self.repo), str(self.bundle), "--corpus", str(self.corpus)]), 0)
        self.assertEqual(self.cli(["build", str(self.bundle), "--guard-json", json.dumps(self.guard),
                                   "--timeout", "15", "--", sys.executable, "build.py"]), 0)

    def batch_spec(self, count=3):
        return {"legs": [{"name": f"leg-{i}", "args": ["testharness-dom"],
                          "expected_cases": CASES, "expected_keys": KEYS}
                         for i in range(count)]}

    def run_batch(self, spec=None):
        return gate.run_batch(self.bundle, self.temp / "batch", spec or self.batch_spec(),
                              self.guard, timeout=15)

    def test_batch_amortizes_input_hashes_and_preserves_leg_verification(self):
        self.prepare()
        with mock.patch.object(gate, "tree_entries", wraps=gate.tree_entries) as scans:
            result = self.run_batch()
        self.assertEqual(result["binding"], "BOUND")
        for root in (self.bundle / "source", self.bundle / "corpus"):
            self.assertEqual(sum(call.args[0] == root for call in scans.call_args_list), 2)
        with mock.patch.object(gate, "tree_entries", wraps=gate.tree_entries) as scans:
            result = gate.verify_batch(self.bundle, self.temp / "batch", candidate_index=self.repo)
        self.assertTrue(result["candidate_index_checked"])
        for root in (self.bundle / "source", self.bundle / "corpus"):
            count = sum(call.args[0] == root for call in scans.call_args_list)
            self.assertGreater(count, 0)
            self.assertLessEqual(count, 2)
        for i in range(3):
            leg = gate.verify(self.bundle, self.temp / "batch" / f"leg-{i}", self.repo)
            self.assertEqual(leg["selected_leg"]["summary"]["counts"]["Fail"], 1)

    def test_batch_failure_has_no_batch_completion(self):
        self.prepare("batch-controls")
        spec = self.batch_spec()
        spec["legs"][1]["env"] = ["ZW_BINDING_BREAK_RESULT=1"]
        with self.assertRaisesRegex(gate.GateError, "empty/non-array"):
            self.run_batch(spec)
        self.assertFalse((self.temp / "batch/batch.json").exists())
        self.assertFalse((self.temp / "batch/leg-2/run.json").exists())
        with self.assertRaises((gate.GateError, OSError)):
            gate.verify_batch(self.bundle, self.temp / "batch")

    def test_batch_postcheck_rejects_corpus_mutation(self):
        self.prepare("batch-controls")
        spec = self.batch_spec()
        spec["legs"][-1]["env"] = ["ZW_BINDING_MUTATE_CORPUS=1"]
        with self.assertRaisesRegex(gate.GateError, "frozen corpus drift"):
            self.run_batch(spec)
        self.assertFalse((self.temp / "batch/batch.json").exists())

    def test_batch_verifier_rejects_any_changed_result(self):
        self.prepare(); self.run_batch()
        p = self.temp / "batch/leg-1/results.json"
        p.write_text(p.read_text().replace('"Fail"', '"Pass"'))
        with self.assertRaisesRegex(gate.GateError, "result bytes drift"):
            gate.verify_batch(self.bundle, self.temp / "batch")

    def test_batch_verifier_rejects_omitted_or_added_legs(self):
        self.prepare(); self.run_batch()
        spec = self.batch_spec(2)
        with self.assertRaises(gate.GateError):
            gate.verify_batch(self.bundle, self.temp / "batch", spec=spec)
        (self.temp / "batch/unplanned-leg").mkdir()
        with self.assertRaises(gate.GateError):
            gate.verify_batch(self.bundle, self.temp / "batch")

    def test_batch_missing_leg_receipt_is_rejected(self):
        self.prepare(); self.run_batch()
        (self.temp / "batch/leg-1/run.json").unlink()
        with self.assertRaises((gate.GateError, OSError)):
            gate.verify_batch(self.bundle, self.temp / "batch")

    def test_batch_candidate_index_checked_once_and_stale_index_rejected(self):
        (self.repo / "part06.js").write_text("hunk1 hunk2 hunk3\n")
        self.prepare(); self.run_batch()
        with self.assertRaisesRegex(gate.GateError, "candidate index differs"):
            gate.verify_batch(self.bundle, self.temp / "batch", candidate_index=self.repo)
        self.git("add", "part06.js")
        with mock.patch.object(gate, "git_index_inputs", wraps=gate.git_index_inputs) as index_read:
            result = gate.verify_batch(self.bundle, self.temp / "batch", candidate_index=self.repo)
        self.assertTrue(result["candidate_index_checked"])
        self.assertEqual(index_read.call_count, 1)

    def test_batch_preflights_every_leg_before_starting_runner(self):
        self.prepare()
        spec = self.batch_spec()
        spec["legs"][-1]["expected_keys"] = [[CASES[0], "same"], [CASES[0], "same"]]
        with self.assertRaises(gate.GateError):
            self.run_batch(spec)
        self.assertFalse((self.temp / "batch/leg-0/plan.json").exists())

    def test_batch_rejects_unsafe_or_duplicate_names_before_execution(self):
        self.prepare()
        for name in ("../escape", "/absolute", ".", "..", "a/b", "leg-0"):
            with self.subTest(name=name):
                spec = self.batch_spec()
                spec["legs"][-1]["name"] = name
                with self.assertRaises(gate.GateError):
                    self.run_batch(spec)
                self.assertFalse((self.temp / "batch/leg-0/plan.json").exists())

    def test_batch_overwrite_is_rejected(self):
        self.prepare(); self.run_batch()
        before = (self.temp / "batch/batch.json").read_bytes()
        with self.assertRaises((gate.GateError, FileExistsError)):
            self.run_batch()
        self.assertEqual((self.temp / "batch/batch.json").read_bytes(), before)

    def test_batch_cli_and_strict_subtest_gate(self):
        self.prepare()
        spec = self.batch_spec(1)
        path = self.temp / "spec.json"
        path.write_text(json.dumps(spec))
        batch_dir = str(self.temp / "batch")
        self.assertEqual(self.cli(["run-batch", str(self.bundle), batch_dir,
                                    "--spec", str(path), "--guard-json", json.dumps(self.guard)]), 0)
        self.assertEqual(self.cli(["verify-batch", str(self.bundle), batch_dir,
                                    "--spec", str(path), "--candidate-index", str(self.repo),
                                    "--require-complete", "--require-subtest-coverage",
                                    "--require-candidate-index"]), 0)

    def test_batch_without_subtest_plan_is_bound_but_not_strictly_accepted(self):
        self.prepare()
        spec = self.batch_spec(1)
        del spec["legs"][0]["expected_keys"]
        self.run_batch(spec)
        self.assertEqual(self.cli(["verify-batch", str(self.bundle), str(self.temp / "batch"),
                                    "--require-subtest-coverage"]), 2)

    def test_one_good_leg_cannot_hide_batch_timeout_or_unchecked_coverage(self):
        self.prepare("batch-controls")
        spec = self.batch_spec(2)
        spec["legs"][1]["env"] = ["ZW_BINDING_TIMEOUT=1"]
        del spec["legs"][1]["expected_keys"]
        self.run_batch(spec)
        good_leg = self.temp / "batch/leg-0"
        result = gate.verify(self.bundle, good_leg)
        self.assertTrue(result["selected_leg"]["summary"]["complete"])
        self.assertFalse(result["complete"])
        self.assertFalse(result["subtest_coverage_checked"])
        for option in ("--require-complete", "--require-subtest-coverage"):
            self.assertEqual(self.cli(["verify", str(self.bundle), str(good_leg), option]), 2)

    def test_guard_change_between_legs_invalidates_batch(self):
        self.prepare()
        wrapper = self.temp / "guard-wrapper.py"
        wrapper.write_text("import subprocess, sys\n" +
                           f"sys.exit(subprocess.call({self.guard!r} + sys.argv[1:]))\n")
        original = gate._run_leg

        def replace_guard_after_leg(*args, **kwargs):
            result = original(*args, **kwargs)
            with wrapper.open("a") as stream:
                stream.write("# externally rebuilt between legs\n")
            return result

        with mock.patch.object(gate, "_run_leg", side_effect=replace_guard_after_leg):
            with self.assertRaisesRegex(gate.GateError, "guard"):
                gate.run_batch(self.bundle, self.temp / "batch", self.batch_spec(),
                               [sys.executable, str(wrapper)], timeout=15)
        self.assertFalse((self.temp / "batch/batch.json").exists())

    def cargo_build(self, mode, bundle=None):
        bundle = bundle or self.bundle
        gate.freeze(self.repo, bundle, self.corpus)
        return gate.build(bundle, "release/zero-wpt-runner",
                          [sys.executable, "build.py", mode, "--message-format=json-render-diagnostics"],
                          self.guard, timeout=15, cargo_bin="zero-wpt-runner")

    def test_cargo_messages_choose_actual_nondefault_executable(self):
        build = self.cargo_build("cargo-ok")
        self.assertFalse((self.bundle / "build/release/zero-wpt-runner").exists())
        self.assertEqual(build["artifact_sha256"], gate.file_sha(self.bundle / "build/custom/zero-wpt-runner"))
        self.run_case()
        self.assertEqual(gate.verify(self.bundle, self.temp / "run")["binding"], "BOUND")

    def test_identical_cargo_artifact_messages_are_deduplicated(self):
        self.cargo_build("cargo-duplicate")
        self.assertTrue((self.bundle / "build.json").is_file())

    def test_cargo_missing_failed_ambiguous_or_foreign_artifacts_are_rejected(self):
        modes = ("cargo-no-finished", "cargo-false-finished", "cargo-ambiguous",
                 "cargo-outside", "cargo-test-profile", "cargo-wrong-target",
                 "cargo-invalid-json", "cargo-duplicate-finished", "cargo-after-finished")
        for mode in modes:
            with self.subTest(mode=mode):
                bundle = self.temp / mode
                with self.assertRaises(gate.GateError):
                    self.cargo_build(mode, bundle)
                self.assertFalse((bundle / "build.json").exists())

    def test_build_records_snapshot_commit_and_source_date_epoch(self):
        with mock.patch.dict(os.environ, {"SOURCE_DATE_EPOCH": "1796947200"}):
            self.prepare()
        build = gate.check_build(self.bundle)
        record = gate.environment_record({"SOURCE_DATE_EPOCH": "1796947200",
                                           "ZERO_BUILD_COMMIT": self.git("rev-parse", "HEAD").decode().strip()})
        for key, expected in record.items():
            self.assertEqual(build["environment"][key], expected)

    def test_format_aliases_cannot_override_wrapper_json_contract(self):
        self.prepare()
        for option in ("--format=json", "--json=false", "--wpt-data=other", "--filter=probe.html"):
            with self.subTest(option=option):
                with self.assertRaises(gate.GateError):
                    gate.run(self.bundle, self.temp / "format-run", ["testharness-dom", option],
                             self.guard, CASES)

    @unittest.skipUnless(shutil.which("make"), "Make entrypoint integration requires make")
    def test_make_exports_do_not_change_unrelated_build_environments(self):
        keys = "BUNDLE BATCH_DIR SPEC RUSTY_V8_ARCHIVE SOURCE_DATE_EPOCH BINDING_TEST_GUARD_JSON".split()
        env = {key: value for key, value in os.environ.items() if key not in keys}
        recipe = ("binding-env-probe:\n\t@python3 -c 'import json, os; " +
                  f'keys = "{" ".join(keys)}".split(); ' +
                  "print(json.dumps({key: os.environ[key] for key in keys if key in os.environ}))'\n")
        command = ["make", "--no-print-directory", "-f", str(HERE.parent / "Makefile"),
                   "-f", "-", "binding-env-probe"]
        values = {key: f"fixture value {index}" for index, key in enumerate(keys)}
        for child_env, arguments, expected in ((env, [], {}), ({**env, **values}, [], values),
                                                (env, [f"{k}={v}" for k, v in values.items()], values)):
            with self.subTest(expected=expected):
                result = subprocess.run(command + arguments, cwd=self.repo, env=child_env,
                                        input=recipe, capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(json.loads(result.stdout), expected)

    @unittest.skipUnless(shutil.which("make"), "Make entrypoint integration requires make")
    def test_make_build_batch_verify_with_fixture_compiler(self):
        # Exercise the actual Make recipes with a tiny compiler fixture. This
        # validates wiring and receipts, not Rust compilation or browser WPT.
        scripts = self.repo / "scripts"
        scripts.mkdir()
        shutil.copyfile(HERE / "zeroweb_binding_gate.py", scripts / "zeroweb_binding_gate.py")
        (self.repo / ".gitignore").write_text("target/\n")
        target = self.repo / "target"
        target.mkdir()
        guard = target / "test-guard"
        guard.write_text("#!" + sys.executable + "\nimport subprocess, sys\n" +
                         "command = sys.argv[sys.argv.index('--') + 1:]\n" +
                         f"sys.exit(subprocess.call({self.guard!r} + command))\n")
        guard.chmod(0o755)
        self.git("add", ".")
        tools = self.temp / "tools"
        tools.mkdir()
        cargo = tools / "cargo"
        cargo.write_text("#!" + sys.executable + "\nimport runpy, sys\n" +
                         "if sys.argv[1:] == ['-Vv']:\n    print('cargo fixture 1.0')\n    sys.exit(0)\n" +
                         "assert sys.argv[1:] == ['build', '--locked', '--release', '--bin', " +
                         "'zero-wpt-runner', '--message-format=json-render-diagnostics']\n" +
                         "sys.argv = ['build.py', 'cargo-ok']\nrunpy.run_path('build.py', run_name='__main__')\n")
        cargo.chmod(0o755)
        archive = self.temp / "archive.a"
        archive.write_bytes(b"fixture archive")
        spec = self.temp / "make-spec.json"
        spec.write_text(json.dumps(self.batch_spec(1)))
        gate.freeze(self.repo, self.bundle, self.corpus)
        env = {**os.environ, "PATH": str(tools) + os.pathsep + os.environ["PATH"],
               "BUNDLE": str(self.bundle), "BATCH_DIR": str(self.temp / "batch"),
               "SPEC": str(spec), "RUSTY_V8_ARCHIVE": str(archive)}
        for goal in ("wpt-binding-build", "wpt-binding-batch", "wpt-binding-verify"):
            result = subprocess.run(["make", "--no-print-directory", "-f", str(HERE.parent / "Makefile"), goal],
                                    cwd=self.repo, env=env, capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, f"{goal}: {result.stdout}\n{result.stderr}")
        result = gate.verify_batch(self.bundle, self.temp / "batch", candidate_index=self.repo)
        self.assertEqual(result["binding"], "BOUND")
        self.assertTrue(result["candidate_index_checked"])
        self.assertEqual(gate.check_build(self.bundle)["selection"]["mode"], "cargo-json")
        # Make's strict target must reject an index changed after the run.
        (self.repo / "part06.js").write_text("hunk1 hunk2 hunk3\n")
        self.git("add", "part06.js")
        result = subprocess.run(["make", "--no-print-directory", "-f", str(HERE.parent / "Makefile"),
                                 "wpt-binding-verify"], cwd=self.repo, env=env,
                                capture_output=True, text=True, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("candidate source differs", result.stderr)

    def test_k349_checked_in_plan_covers_all_136_subtests(self):
        root = HERE.parent / "tests/wpt-runner/binding-plans/k349"
        cases = json.loads((root / "expected-cases.json").read_text())
        keys = json.loads((root / "expected-keys.json").read_text())
        source = json.loads((root / "plan-source.json").read_text())
        self.assertEqual(cases, [source["case"]])
        self.assertEqual(len(keys), 136)
        self.assertEqual(len({tuple(key) for key in keys}), 136)
        self.assertEqual({key[0] for key in keys}, set(cases))
        self.assertEqual(sum("importNode" in key[1] for key in keys), 4)


if __name__ == "__main__":
    unittest.main(verbosity=2)
