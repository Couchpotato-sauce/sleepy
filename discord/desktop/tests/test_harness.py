"""Check that every desktop loader module has test or fixture evidence.

The upgrade gate runs this file with the other Python tests, then runs the
full Cargo suites with the real Phoenix binary. A new module without its own
tests must be mapped here to the external test or locator check that covers
it, so a version bump reports the gap instead of silently skipping the hook.
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "source" / "crates" / "sleepy-quiet" / "src"

# Modules without inline `#[test]` functions and the tests that exercise their
# runtime contract or locate their patch sites on the real desktop binary.
EXTERNAL_EVIDENCE = {
    "composer": ["locs::bench::cache_round_trips_on_the_real_binary"],
    "counts": ["locs::bench::cache_round_trips_on_the_real_binary"],
    "expiry": ["locs::bench::cache_round_trips_on_the_real_binary"],
    "gateway_hook": [
        "locs::bench::cache_round_trips_on_the_real_binary",
        "filters::gateway::prefilter_tests::forces_hoisting_off_in_ready",
    ],
    "settings": [
        "locs::bench::cache_round_trips_on_the_real_binary",
        "divhide::tests::hides_settings_nitro_and_shop_rows",
    ],
    "stream": ["locs::bench::cache_round_trips_on_the_real_binary"],
    "textblock": ["locs::bench::cache_round_trips_on_the_real_binary"],
}


def source_files():
    return sorted(SRC.rglob("*.rs"))


def module_name(path: Path) -> str:
    rel = path.relative_to(SRC).with_suffix("")
    parts = list(rel.parts)
    if parts[-1] == "mod":
        parts.pop()
    return "::".join(parts)


def collect_tests():
    """Return test function names declared anywhere in sleepy-quiet."""
    names = set()
    for path in source_files():
        lines = path.read_text(encoding="utf-8").splitlines()
        pending = False
        for line in lines:
            stripped = line.strip()
            if stripped.startswith("#[test]"):
                pending = True
                continue
            if pending:
                match = re.search(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", stripped)
                if match:
                    names.add(match.group(1))
                    pending = False
                elif stripped and not stripped.startswith("#["):
                    pending = False
    return names


def module_tests(path: Path):
    """Return test function names declared in one module file."""
    names = set()
    lines = path.read_text(encoding="utf-8").splitlines()
    pending = False
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("#[test]"):
            pending = True
            continue
        if pending:
            match = re.search(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", stripped)
            if match:
                names.add(match.group(1))
                pending = False
            elif stripped and not stripped.startswith("#["):
                pending = False
    return names


class HarnessCoverageTest(unittest.TestCase):
    def test_every_module_has_test_or_recorded_evidence(self):
        all_tests = collect_tests()
        missing = []
        for path in source_files():
            mod = module_name(path)
            if mod in ("lib", "filters"):
                continue
            inline = module_tests(path)
            evidence = EXTERNAL_EVIDENCE.get(mod, [])
            if not inline and not evidence:
                missing.append(mod)
            for full_name in evidence:
                fn = full_name.rsplit("::", 1)[-1]
                if fn not in all_tests:
                    missing.append(f"{mod} -> missing test {full_name}")
        self.assertEqual(missing, [], f"uncovered desktop modules: {missing}")

    def test_external_evidence_is_not_stale(self):
        known = {module_name(path) for path in source_files()}
        stale = sorted(set(EXTERNAL_EVIDENCE) - known)
        self.assertEqual(stale, [], f"stale evidence entries: {stale}")

    def test_check_fixture_requires_every_locator_family(self):
        script = (ROOT / "source" / "check-fixture.sh").read_text(encoding="utf-8")
        for locator in (
            "access gate",
            "build expiry",
            "gateway registry",
            "http transport",
            "host allocator",
            "pending counts",
            "relationship counts",
            "resolve font",
            "settings section",
            "store persist",
            "stream quality",
            "server tags",
        ):
            self.assertIn(f"'{locator}'" if locator != "server tags" else "server tags", script)


if __name__ == "__main__":
    unittest.main(verbosity=2)
