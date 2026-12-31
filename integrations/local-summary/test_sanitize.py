#!/usr/bin/env python3
import copy, json, pathlib, subprocess, sys, unittest
from sanitize import summarize, MAX_BYTES
ROOT=pathlib.Path(__file__).parent
FIX=json.loads((ROOT/"synthetic-snapshot.json").read_text())
def run(data): return summarize(json.dumps(data).encode())
class Cases(unittest.TestCase):
    def test_exact_allowlist(self):
        self.assertEqual(run(FIX),{"schema":"mahdiyar.tlig.resource-summary.v1","cpu_usage_pct_rounded5":30,"memory_available_pct_rounded5":65,"swap_used_pct_rounded5":5,"pressure_cpu_pct_rounded5":5,"pressure_memory_pct_rounded5":5,"pressure_io_pct_rounded5":0})
    def test_private_excluded(self):
        self.assertNotIn("synthetic-private",json.dumps(run(FIX)))
        self.assertNotIn("/synthetic",json.dumps(run(FIX)))
    def test_unavailable_not_zero(self):
        f=copy.deepcopy(FIX); f["cpu"]["usage"]=None; f["pressure"]=None; f["mem"]["total"]=0; f["mem"]["available"]=0; f["mem"]["swap_total"]=0; f["mem"]["swap_used"]=0
        self.assertTrue(all(v is None for k,v in run(f).items() if k!="schema"))
    def test_unknown_nested_ignored(self):
        f=copy.deepcopy(FIX);f["future_field"]="synthetic-private-secret";f["cpu"]["future_arg"]="synthetic-private-secret"
        self.assertEqual(run(f),run(FIX))
    def test_bad_values(self):
        for v in (True,-1,101,"99",float("inf"),float("nan")):
            f=copy.deepcopy(FIX);f["cpu"]["usage"]=v
            with self.subTest(v=v), self.assertRaises((ValueError,OverflowError)): run(f)
    def test_invalid_byte_counter(self):
        f=copy.deepcopy(FIX);f["mem"]["available"]=1001
        with self.assertRaises(ValueError): run(f)
    def test_bench_report_rejected(self):
        with self.assertRaises(ValueError): run({"results":[]})
    def test_duplicate_key_rejected(self):
        with self.assertRaises(ValueError): summarize(b'{"cpu":{},"cpu":{}}')
    def test_bounded_input(self):
        with self.assertRaises(ValueError): summarize(b' '*(MAX_BYTES+1))
    def test_explicit_opt_in(self):
        r=subprocess.run([sys.executable,str(ROOT/"sanitize.py")],input=json.dumps(FIX).encode(),capture_output=True)
        self.assertEqual(r.returncode,2);self.assertEqual(r.stdout,b"")
    def test_fail_closed_stderr(self):
        r=subprocess.run([sys.executable,str(ROOT/"sanitize.py"),"--allow-local-summary"],input=b'{"private":"synthetic-private-secret"}',capture_output=True)
        self.assertEqual(r.returncode,1);self.assertEqual(r.stdout,b"");self.assertNotIn(b"synthetic-private",r.stderr)
    def test_cli_valid(self):
        r=subprocess.run([sys.executable,str(ROOT/"sanitize.py"),"--allow-local-summary"],input=json.dumps(FIX).encode(),capture_output=True)
        self.assertEqual(r.returncode,0);self.assertEqual(json.loads(r.stdout),run(FIX))
if __name__=="__main__": unittest.main(verbosity=2)
