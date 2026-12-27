#!/usr/bin/env python3
"""Changes the code of src/ in small ways, and looks for each whether a test notices.

    python3 tests/mutants/run.py                          # the whole crate
    python3 tests/mutants/run.py --files 'index|rings'    # the files whose names match

cargo-mutants lists the changes, such as a function that returns a default or a `<` that is a `<=`. It would also run all tests
for each of them, which takes days for this crate. This script finds out once which test reaches which line, and runs for a
change only those, from the fastest on until one fails. Most changes replace the body of a function. They go into one build
together, and an environment variable picks the one that a run has. The others get a build each.

A change that no test notices is an error unless tests/mutants/unnoticed.txt has it, with a reason that says why no test can or has to.
What is not in the list gets a second try with every test, however long that takes. So does a change that ran out of time in a
build that is not optimised, because it can just be slow. The script exits with 1 if a change is left, and names those of the
list that a test notices by now.

It needs cargo-mutants and the component llvm-tools of the toolchain. Everything that it makes goes to target/mutants, and
results.jsonl there says what became of each change.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
WORK = ROOT / "target/mutants"
LISTED = ROOT / "tests/mutants/unnoticed.txt"

# Suites that need files or another process, or look at no code of the crate.
LEFT_OUT = {"corpus", "guard_pages"}

# Tests that compare times, which fail on a machine that has other work, or that need several threads.
TIMED = re.compile(r"time_grows|takes_no_longer|in_proportion|slow_down|cost_no_more|costs_nothing|in_one_pass|threads_that")

# The seconds of tests that a change gets in the first round. The slowest tests repeat what faster ones look at.
FIRST_ROUND = 25

# The most KiB that a run may take. A change can make a loop that fills the memory.
MOST_MEMORY = 3 << 20

# What a build with all function bodies gets, so that one of them can be chosen. It reads the variable without an allocation,
# because some tests count those.
SWITCH = """
#[doc(hidden)]
#[inline]
pub fn __mutant(number: u32) -> bool {
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static CHOSEN: AtomicU32 = AtomicU32::new(u32::MAX);
    #[cold]
    fn choose() -> u32 {
        unsafe extern "C" { fn getenv(name: *const u8) -> *const u8; }
        let mut chosen = 0;
        unsafe {
            let mut digit = getenv(b"MUTANT\\0".as_ptr());
            while !digit.is_null() && *digit != 0 {
                chosen = chosen * 10 + (*digit - b'0') as u32;
                digit = digit.add(1);
            }
        }
        CHOSEN.store(chosen, Relaxed);
        chosen
    }
    let chosen = CHOSEN.load(Relaxed);
    number == if chosen == u32::MAX { choose() } else { chosen }
}
"""


def environment(**more):
    """The environment of every build and run, without what a caller may have set for other builds."""
    kept = {name: value for name, value in os.environ.items() if name not in {"JSTRICT_CORPUS", "MUTANT", "RUSTFLAGS"}}
    return {**kept, "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_TERM_COLOR": "never", "PROPTEST_CASES": "200", **more}


def copy_of_the_tree(name):
    """A new copy of the repository, without what builds have made."""
    tree = WORK / name
    shutil.rmtree(tree, ignore_errors=True)
    shutil.copytree(ROOT, tree, ignore=lambda directory, names: {".git", "fuzz", "target"} & set(names))
    return tree


def copy_of_a_target(source, target):
    """A copy of what a build has made, which shares the blocks on the disk where the file system can."""
    options = ["-cR"] if sys.platform == "darwin" else ["-R", "--reflink=auto", "--preserve=timestamps"]
    subprocess.run(["cp", *options, source, target], check=True)


def build(tree, target, suites, **more):
    """Builds the tests of these suites and gives their programs, or None if something does not compile.

    The suite of the unit tests is `lib`.
    """
    chosen = [part for suite in suites for part in (["--lib"] if suite == "lib" else ["--test", suite])]
    command = ["cargo", "test", "--no-run", "--quiet", "--locked", "--all-features", "--message-format=json", *chosen]
    done = subprocess.run(command, cwd=tree, env=environment(CARGO_TARGET_DIR=str(target), **more), capture_output=True, text=True)
    if done.returncode != 0:
        return None
    programs = {}
    for message in messages(done.stdout):
        if message.get("executable") and message["profile"]["test"]:
            of = message["target"]
            programs["lib" if "lib" in of["kind"] else of["name"]] = message["executable"]
    return programs


def messages(output):
    """The messages of cargo in its output."""
    return [json.loads(line) for line in output.splitlines() if line.startswith("{")]


def passes(program, tests, tree, limit, **more):
    """Whether all of these tests pass, or None if they take more than `limit` seconds or too much memory."""
    command = [program, "--exact", "--test-threads", "1", *tests]
    silent = subprocess.DEVNULL
    child = subprocess.Popen(command, cwd=tree, env=environment(**more), stdout=silent, stderr=silent, start_new_session=True)
    start = looked = time.monotonic()
    while True:
        try:
            return child.wait(timeout=0.3) == 0
        except subprocess.TimeoutExpired:
            now = time.monotonic()
        if now - start < limit and now - looked < 1:
            continue
        looked = now
        size = subprocess.run(["ps", "-o", "rss=", "-p", str(child.pid)], capture_output=True, text=True).stdout.strip()
        if now - start >= limit or size.isdigit() and int(size) > MOST_MEMORY:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
            return None


def lines_that_tests_reach(workers):
    """For each file and line the tests that reach it, each with its seconds, its suite and its name."""
    tree = copy_of_the_tree("coverage")
    suites = {file.stem for file in (tree / "tests").glob("*.rs")} | {file.parent.name for file in (tree / "tests").glob("*/main.rs")}
    raw = WORK / "raw"
    shutil.rmtree(raw, ignore_errors=True)
    raw.mkdir()
    flags = {"RUSTFLAGS": "-C instrument-coverage", "LLVM_PROFILE_FILE": str(raw / "build-%p.profraw")}
    programs = build(tree, WORK / "target-coverage", ["lib", *sorted(suites - LEFT_OUT)], **flags)
    if programs is None:
        raise SystemExit("the tests do not compile")
    sysroot = subprocess.run(["rustc", "--print", "sysroot"], cwd=tree, capture_output=True, text=True, check=True).stdout.strip()
    tools = next(pathlib.Path(sysroot).glob("lib/rustlib/*/bin/llvm-cov"), None)
    if tools is None:
        raise SystemExit("the toolchain has no llvm-cov: rustup component add llvm-tools")

    def reached_by(numbered):
        """The seconds of a test and the lines that it reaches, or None if it fails."""
        number, (suite, test) = numbered
        profile, data = raw / f"{number}.profraw", raw / f"{number}.profdata"
        start = time.monotonic()
        if not passes(programs[suite], [test], tree, 600, LLVM_PROFILE_FILE=str(profile)):
            return None
        seconds = round(time.monotonic() - start, 3)
        subprocess.run([tools.with_name("llvm-profdata"), "merge", "-sparse", profile, "-o", data], check=True)
        report = [tools, "export", "--format=lcov", f"--instr-profile={data}", programs[suite]]
        report = subprocess.run(report, check=True, capture_output=True, text=True).stdout
        profile.unlink()
        data.unlink()
        return seconds, lines_in(report, tree)

    tests = [(suite, test) for suite, program in programs.items() for test in tests_in(program, tree) if not TIMED.search(test)]
    lines = collections.defaultdict(list)
    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        for (suite, test), found in zip(tests, pool.map(reached_by, enumerate(tests))):
            if found is None:
                raise SystemExit(f"{suite}: {test} fails without a change")
            for line in found[1]:
                lines[line].append((found[0], suite, test))
    return lines


def tests_in(program, tree):
    """The names of the tests in a program."""
    command = [program, "--list", "--format", "terse"]
    listed = subprocess.run(command, cwd=tree, env=environment(LLVM_PROFILE_FILE="/dev/null"), capture_output=True, text=True, check=True)
    return [line.removesuffix(": test") for line in listed.stdout.splitlines() if line.endswith(": test")]


def lines_in(report, tree):
    """The files and lines of src/ that ran at least once, by a report in the format of lcov."""
    file, found = "", []
    for line in report.splitlines():
        if line.startswith("SF:"):
            file = line[3:].removeprefix(f"{tree}/")
        elif line.startswith("DA:") and file.startswith("src/"):
            number, count = line[3:].split(",")[:2]
            if int(count) > 0:
                found.append((file, int(number)))
    return found


def changed(text, span, replacement):
    """The text with another part at a span, whose lines and columns count from 1."""
    lines = text.split("\n")
    offsets = [sum(len(line) + 1 for line in lines[: place["line"] - 1]) + place["column"] - 1 for place in (span["start"], span["end"])]
    start, end = offsets
    return text[:start] + replacement + text[end:]


def build_with_switches(mutants, suites, cores):
    """One build with every function body that can stand behind a switch: its programs, its tree and the numbers of those."""
    tree, target = copy_of_the_tree("switched"), WORK / "target-switched"
    flags = {"RUSTFLAGS": "--cap-lints=warn", "CARGO_PROFILE_DEV_OPT_LEVEL": "2", "CARGO_BUILD_JOBS": str(cores)}
    # The type behind `impl Trait` is that of the body, so another body cannot stand beside it.
    bodies = [mutant for mutant in mutants if mutant["genre"] == "FnValue" and "impl " not in mutant["function"]["return_type"]]
    bodies = {mutant["number"]: mutant for mutant in bodies}
    files = {file: (ROOT / file).read_text(encoding="utf-8") for file in {mutant["file"] for mutant in mutants} | {"src/lib.rs"}}
    check = ["cargo", "check", "--quiet", "--lib", "--locked", "--all-features", "--message-format=json"]
    while True:
        places = {}
        for file, text in files.items():
            text = with_switches(text, [mutant for mutant in bodies.values() if mutant["file"] == file])
            (tree / file).write_text(text + (SWITCH if file == "src/lib.rs" else ""), encoding="utf-8")
            for number, line in enumerate(text.split("\n"), 1):
                if found := re.search(r"// mutant (\d+)$", line):
                    places[file, number] = int(found[1])
        done = subprocess.run(check, cwd=tree, env=environment(CARGO_TARGET_DIR=str(target), **flags), capture_output=True, text=True)
        if done.returncode == 0:
            break
        # A body of the wrong type, or one in a `const fn`, leaves the build, and gets one of its own later.
        errors = [message["message"] for message in messages(done.stdout) if (message.get("message") or {}).get("level") == "error"]
        wrong = {number for error in errors for number in switches_of(error, places)}
        if not wrong:
            raise SystemExit("\n".join(["the build with switches fails", *(error["rendered"] for error in errors[:3])]))
        bodies = {number: mutant for number, mutant in bodies.items() if number not in wrong}
    programs = build(tree, target, suites, **flags)
    if programs is None:
        raise SystemExit("the tests do not compile with switches")
    return programs, tree, set(bodies)


def with_switches(text, mutants):
    """The text of a file with each of these bodies in front of the one that is there, behind the question for its number."""
    by_place = collections.defaultdict(list)
    for mutant in mutants:
        by_place[mutant["span"]["start"]["line"], mutant["span"]["start"]["column"]].append(mutant)
    # From the last one on, so that the places of the others stay right.
    for (line, column), bodies in sorted(by_place.items(), reverse=True):
        switches = [(body["number"], body["replacement"]) for body in bodies]
        switches = [f"if crate::__mutant({number}) {{ return {other}; }} // mutant {number}" for number, other in switches]
        place = {"line": line, "column": column}
        text = changed(text, {"start": place, "end": place}, "\n".join(["", *switches, ""]))
    return text


def switches_of(error, places):
    """The numbers of the switches that an error of the compiler is about."""
    lines = [(span["file_name"], line) for span in error["spans"] for line in range(span["line_start"], span["line_end"] + 1)]
    if found := {places[line] for line in lines if line in places}:
        return found
    # It can also show in the body that was there. The switches in front of that are the last ones above.
    for file, line in lines[:1]:
        while line > 0 and (file, line) not in places:
            line -= 1
        while (file, line) in places:
            found.add(places[file, line])
            line -= 1
    return found


def tests_for(mutant, lines, seconds, otherwise):
    """The tests that reach a change, the fastest first, or `otherwise` if none does. `seconds` are those that it may take."""
    first, last = mutant["span"]["start"]["line"], mutant["span"]["end"]["line"]
    # A test has a time in each suite, and the same one for every line.
    tests = {test for line in range(first, last + 1) for test in lines.get((mutant["file"], line), ())} or otherwise
    chosen, spent = [], 0
    for test in sorted(tests):
        if chosen and spent + test[0] > seconds:
            break
        chosen.append(test)
        spent += test[0]
    return chosen


def first_failure(tests, programs, tree, **more):
    """Runs tests in groups, each twice as long as the one before: the outcome and the group that fails, or None."""
    tests, longest = collections.deque(tests), 0.5
    while tests:
        group, spent = collections.defaultdict(list), 0
        while tests and (spent == 0 or spent + tests[0][0] <= longest):
            seconds, suite, test = tests.popleft()
            group[suite].append(test)
            spent += seconds
        longest *= 2
        for suite, names in group.items():
            passed = passes(programs[suite], names, tree, 20 + 10 * spent, **more)
            if not passed:
                return ("timeout" if passed is None else "caught"), f"{suite}: {', '.join(names[:3])}"
    return None


def judge_alone(mutant, tree, target, tests, **more):
    """The outcome of a change that gets a build of its own, and the tests that notice it."""
    file = tree / mutant["file"]
    original = file.read_text(encoding="utf-8")
    file.write_text(changed(original, mutant["span"], mutant["replacement"] + " "), encoding="utf-8")
    try:
        by_suite = collections.defaultdict(list)
        for test in tests:
            by_suite[test[1]].append(test)
        others = sorted(by_suite.keys() - {"lib"}, key=lambda suite: sum(seconds for seconds, _, _ in by_suite[suite]))
        for suite in ["lib", *others]:
            programs = build(tree, target, [suite], CARGO_BUILD_JOBS="2", **more)
            if programs is None:
                return "unviable", None
            if failure := first_failure(by_suite[suite], programs, tree):
                return failure
        return "missed", None
    finally:
        file.write_text(original, encoding="utf-8")


class Results:
    """What became of each change, which goes to results.jsonl as it comes in."""

    def __init__(self):
        """No change has been judged."""
        self.outcomes = {}
        self.lock = threading.Lock()
        self.start = time.monotonic()
        self.file = (WORK / "results.jsonl").open("w", encoding="utf-8")

    def add(self, mutant, outcome, tests):
        """Takes the outcome of a change. One of a second round replaces that of the first."""
        with self.lock:
            self.outcomes[mutant["number"]] = outcome
            print(json.dumps({"change": mutant["name"], "outcome": outcome, "tests": tests}), file=self.file, flush=True)

    def say(self, what):
        """Prints the outcomes so far."""
        print(f"{time.monotonic() - self.start:.0f} s: {what}: {dict(collections.Counter(self.outcomes.values()))}", flush=True)


def judge_all(mutants, switched, lines, first_target, workers, results, is_second):
    """Judges each of these changes, those with a switch first."""
    programs, tree, numbers = switched
    seconds = sys.maxsize if is_second else FIRST_ROUND
    everything = {test for tests in lines.values() for test in tests} if is_second else set()

    def with_a_switch(mutant):
        """Judges a change in the build that has all of them."""
        tests = tests_for(mutant, lines, seconds, everything)
        results.add(mutant, *(first_failure(tests, programs, tree, MUTANT=str(mutant["number"])) or ("missed", None)))

    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        list(pool.map(with_a_switch, [mutant for mutant in mutants if mutant["number"] in numbers]))
    results.say("with a switch")

    waiting = collections.deque(mutant for mutant in mutants if mutant["number"] not in numbers)
    # In the second round the time goes into the tests, and in the first one into the builds.
    more = {"CARGO_PROFILE_DEV_OPT_LEVEL": "2"} if is_second else {}

    def work(number):
        """Judges one change after the other, in a tree of its own."""
        tree, target = copy_of_the_tree(f"tree-{number}"), WORK / f"target-{number}"
        if not target.exists():
            copy_of_a_target(first_target, target)
        while True:
            try:
                mutant = waiting.popleft()
            except IndexError:
                return
            results.add(mutant, *judge_alone(mutant, tree, target, tests_for(mutant, lines, seconds, everything), **more))

    with concurrent.futures.ThreadPoolExecutor(workers) as pool:
        list(pool.map(work, range(min(workers, len(waiting)))))
    results.say("with a build of its own")


def name_of(mutant):
    """The name of a change without its line and its column, which other changes to the file would move."""
    return re.sub(r":\d+:\d+: ", ": ", mutant["name"], count=1)


def main():
    """Judges every change, and gives the names of those that no test notices and nobody has explained."""
    arguments = argparse.ArgumentParser(description="Looks for changes to the code that no test notices.")
    arguments.add_argument("--files", default="", help="a pattern for the names of the files, such as 'index|rings'")
    arguments.add_argument("--workers", type=int, default=os.cpu_count() or 1, help="how many changes are judged at a time")
    options = arguments.parse_args()
    WORK.mkdir(parents=True, exist_ok=True)

    command = ["cargo", "mutants", "--list", "--json", "--all-features"]
    listed = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=True).stdout
    mutants = [{**mutant, "number": number} for number, mutant in enumerate(json.loads(listed), 1)]
    mutants = [mutant for mutant in mutants if re.search(options.files, mutant["file"])]
    results = Results()
    lines = lines_that_tests_reach(options.workers)
    suites = sorted({suite for tests in lines.values() for _, suite, _ in tests})
    results.say(f"{len(mutants)} changes, and {len({test for tests in lines.values() for test in tests})} tests")
    switched = build_with_switches(mutants, suites, options.workers)
    first_target = WORK / "target-first"
    if build(copy_of_the_tree("tree-first"), first_target, suites, CARGO_BUILD_JOBS=str(options.workers)) is None:
        raise SystemExit("the tests do not compile")
    judge_all(mutants, switched, lines, first_target, options.workers, results, is_second=False)

    explained = [line for line in LISTED.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")]
    explained = collections.Counter(explained)

    def with_outcome(*outcomes):
        """The changes that came out as one of these."""
        return [mutant for mutant in mutants if results.outcomes[mutant["number"]] in outcomes]

    def unexplained():
        """The changes that no test notices, with a name that the list does not have as often."""
        left = with_outcome("missed")
        times = collections.Counter(map(name_of, left))
        return [mutant for mutant in left if times[name_of(mutant)] > explained[name_of(mutant)]]

    slow = [mutant for mutant in with_outcome("timeout") if mutant["number"] not in switched[2]]
    if again := unexplained() + slow:
        judge_all(again, switched, lines, first_target, options.workers, results, is_second=True)
    # A change that takes too long here may only be slow, and be missed on another machine.
    for name, times in (explained - collections.Counter(map(name_of, with_outcome("missed", "timeout")))).items():
        if re.search(options.files, name.split(": ")[0]):
            print(f"a test notices {times} by now of what tests/mutants/unnoticed.txt has as: {name}")
    return [mutant["name"] for mutant in unexplained()]


if __name__ == "__main__":
    found = main()
    print("\n".join(f"no test notices this: {name}" for name in found) or "a test notices every change that is not in tests/mutants/unnoticed.txt")
    sys.exit(1 if found else 0)
