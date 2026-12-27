"""Run the public completion replay, optionally followed by the mobile fixture."""

import argparse
import json
import re
import shutil
import sqlite3
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURE = ROOT / "tests/fixtures/quests/progress_active.json"
MOBILE = "636837ed4710f490dc234d9107b676494cc337c3"


def sql(name):
    # Exercise the Worker's own statements, including its conflict policy.
    source = (ROOT / "src/quests/repository.rs").read_text()
    match = re.search(rf'pub fn {name}_sql\(\) -> &\'static str \{{\s*"([^"]+)"', source)
    if not match:
        raise ValueError(f"Cannot read {name}_sql from repository.rs")
    return match[1]


class PublicCompletion(unittest.TestCase):
    def test_day_one_replay_preserves_one_credit(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript((ROOT / "migrations/0009_quests.sql").read_text())
        day = json.loads(FIXTURE.read_text())["days"][0]
        self.assertEqual((day["day"], day["confirmation"]), (1, "public"))
        self.assertEqual(
            db.execute("SELECT quest_id, confirmation FROM quest_schedule "
                       "WHERE day = 1 AND variant = 'standard'").fetchone(),
            (day["questId"], day["confirmation"]),
        )

        # Start after public verification. There is no profile event verifier yet.
        account = "ab" * 32
        completion = (account, 1, day["questId"], "public", 1, day["completedAt"])
        insert = sql("insert_completion_if_absent")
        self.assertEqual(db.execute(insert, completion).rowcount, 1)
        self.assertEqual(db.execute(insert, completion).rowcount, 0)
        self.assertEqual(
            db.execute(sql("load_completions"), (account,)).fetchall(),
            [completion[1:]],
        )


def mobile_check(repo, work, dart):
    """Use pinned app code with the caller's already resolved Dart dependencies."""
    config = json.loads((repo / "mobile/.dart_tool/package_config.json").read_text())
    packages = {p["name"]: p for p in config["packages"] if p["rootUri"].startswith("file:")}

    def bind(name):
        packages[name] = dict(name=name, rootUri=(work / name).as_uri() + "/",
                              packageUri="lib/", languageVersion="3.11")
        return work / name / "lib"

    def write(path, data):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)

    def git(*args):
        return subprocess.check_output(["git", "-C", repo, *args], text=True)

    for package in ("quest_api_client", "quest_repository"):
        dest = bind(package)
        prefix = f"mobile/packages/{package}/lib/"
        for path in git("ls-tree", "-r", "--name-only", MOBILE, "--", prefix).splitlines():
            write(dest / Path(path).relative_to(prefix), git("show", f"{MOBILE}:{path}"))

    app = bind("openvine")
    for path in ("features/feature_flags/models/feature_flag.dart",
                 "features/feature_flags/services/build_configuration.dart",
                 "providers/thirty_days_quest_providers.dart"):
        write(app / path, git("show", f"{MOBILE}:mobile/lib/{path}"))

    # Substitute only platform dependencies. Keep the provider gates and repository intact.
    write(bind("flutter_riverpod") / "flutter_riverpod.dart", "export 'package:riverpod/riverpod.dart';")
    write(app / "config/song_catalog_config.dart", "class SongCatalogConfig {static const isConfigured=false;}")
    export = "export 'package:openvine/test_ports.dart';"
    for name in ("cache_sync", "flutter_timezone", "unified_logger"):
        write(bind(name) / f"{name}.dart", export)
    for path in ("features/feature_flags/providers/feature_flag_providers",
                 "providers/auth_providers", "providers/nostr_client_provider",
                 "providers/service_providers", "services/nip98_auth_service",
                 "services/nip98_http_client", "utils/detached_future"):
        write(app / f"{path}.dart", export)
    shutil.copy(HERE / "test_ports.dart", app)
    shutil.copy(HERE / "check.dart", work)
    shutil.copy(FIXTURE, work)
    write(work / ".dart_tool/package_config.json",
          json.dumps(dict(configVersion=2, packages=list(packages.values()))))

    for mode in ("on", "off"):
        defines = ["-DFF_THIRTY_DAYS_OF_DIVINE=true"] if mode == "on" else []
        subprocess.run([dart, "--disable-dart-dev", *defines, "check.dart", mode],
                       cwd=work, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mobile", type=Path, help="local divine-mobile repository")
    parser.add_argument("--dart", default="dart", help="path to the Dart SDK executable")
    args = parser.parse_args()
    result = unittest.main(argv=["run.py"], exit=False, verbosity=2).result
    if not result.wasSuccessful():
        raise SystemExit(1)
    if args.mobile:
        with tempfile.TemporaryDirectory() as scratch:
            mobile_check(args.mobile.resolve(), Path(scratch).resolve(), args.dart)
