"""Compare the shipped helper with the embedded planner on one fixture.

    compare.py <helper-binary> <embedded-sweetpad> <shipped-sweetpad>

Both planners must return the same plan. Prints sizes and median wall times as JSON.
"""
import json
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

from check import fixture

RUNS = 7


def timed(command, data=None):
    start = time.perf_counter()
    result = subprocess.run(command, input=data, capture_output=True, text=True, timeout=120)
    elapsed = time.perf_counter() - start
    assert result.returncode == 0, result.stderr
    return result.stdout, elapsed * 1000


def compare(hosts, versions, root):
    request = fixture(root)
    data = json.dumps(request, default=str)
    cache = request["resolvedPackages"] / "plugins"
    times = {}
    # The first plan also resolves the workspace, so neither side is charged for it.
    timed(hosts["helper"], data)
    plans = {}
    for case, runs in (("cold plugin cache", 3), ("warm plugin cache", RUNS)):
        for _ in range(runs):
            for name, host in hosts.items():
                if case.startswith("cold"):
                    shutil.rmtree(cache)
                    shutil.rmtree(request["targets"][0]["outputDirectory"])
                output, elapsed = timed(host, data)
                plans[name] = json.loads(output)
                times.setdefault(f"plan, {case}: {name}", []).append(elapsed)
            assert plans["helper"] == plans["embedded"], plans
    for _ in range(RUNS * 3):
        for name, command in versions.items():
            times.setdefault(f"startup: {name}", []).append(timed(command)[1])
    return {name: round(statistics.median(values), 1) for name, values in times.items()}


if __name__ == "__main__":
    helper, embedded, shipped = (str(Path(argument).resolve()) for argument in sys.argv[1:])
    with tempfile.TemporaryDirectory() as temporary:
        medians = compare(
            {"helper": [helper], "embedded": [embedded, "internal", "swiftpm", "plan"]},
            {"helper": [helper, "--version"], "embedded CLI": [embedded, "--version"],
             "shipped CLI": [shipped, "--version"]}, Path(temporary))
    sizes = {name: Path(path).stat().st_size
             for name, path in (("helper", helper), ("embedded CLI", embedded), ("shipped CLI", shipped))}
    print(json.dumps({"identicalPlans": True, "bytes": sizes, "medianMilliseconds": medians}, indent=2))
