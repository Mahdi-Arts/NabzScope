#!/usr/bin/env python3
"""Opt-in local-only coarse export from TLIG snapshot 17f18b4. Does not launch TLIG."""
import json, math, sys
MAX_BYTES = 16 * 1024 * 1024
SCHEMA = "mahdiyar.tlig.resource-summary.v1"
def _unique(pairs):
    out = {}
    for key,val in pairs:
        if key in out:
            raise ValueError("duplicate key")
        out[key]=val
    return out
def _constant(_):
    raise ValueError("nonfinite")
def _obj(v):
    if not isinstance(v,dict): raise ValueError("object required")
    return v
def _pct(v):
    if v is None: return None
    if isinstance(v,bool) or not isinstance(v,(int,float)) or not math.isfinite(v) or not 0<=v<=100:
        raise ValueError("invalid percent")
    return min(100, int(v/5+0.5)*5)
def _bytes(v):
    if type(v) is not int or v<0 or v>2**64-1: raise ValueError("invalid byte count")
    return v
def _ratio(used,total):
    used,total=_bytes(used),_bytes(total)
    if used>total: raise ValueError("invalid counter")
    return _pct(100*used/total) if total else None
def summarize(raw):
    if len(raw)>MAX_BYTES: raise ValueError("input too large")
    snapshot=_obj(json.loads(raw,object_pairs_hook=_unique,parse_constant=_constant))
    # Verify a snapshot envelope, not the --bench Report format.
    required={"t","generation","cpu","mem","pressure","disks","nets","gpus","npus","temps","fans","power","procs"}
    if not required.issubset(snapshot): raise ValueError("snapshot envelope required")
    cpu,mem=_obj(snapshot["cpu"]),_obj(snapshot["mem"])
    pressure=snapshot["pressure"]
    if pressure is not None: pressure=_obj(pressure)
    return {
        "schema":SCHEMA,
        "cpu_usage_pct_rounded5":_pct(cpu["usage"]),
        "memory_available_pct_rounded5":_ratio(mem["available"],mem["total"]),
        "swap_used_pct_rounded5":_ratio(mem["swap_used"],mem["swap_total"]),
        "pressure_cpu_pct_rounded5":_pct(pressure["cpu"]) if pressure is not None else None,
        "pressure_memory_pct_rounded5":_pct(pressure["memory"]) if pressure is not None else None,
        "pressure_io_pct_rounded5":_pct(pressure["io"]) if pressure is not None else None,
    }
def main():
    if sys.argv[1:] != ["--allow-local-summary"]:
        print("Usage: sanitize.py --allow-local-summary < snapshot.json",file=sys.stderr)
        return 2
    try:
        summary=summarize(sys.stdin.buffer.read(MAX_BYTES+1))
        print(json.dumps(summary,ensure_ascii=True,sort_keys=True))
    except (ValueError,TypeError,KeyError,OverflowError,UnicodeError,RecursionError):
        # Do not log raw JSON, key names, process arguments, or paths.
        print("Rejected: input is not a supported bounded snapshot.",file=sys.stderr)
        return 1
    return 0
if __name__=="__main__":
    sys.exit(main())
