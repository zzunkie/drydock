#!/usr/bin/env python3
"""Count the contracts on Stellar mainnet that were upgraded as part of a fleet.

    python3 examples/fleets/count.py        # needs git, downloads about 60 MB

The data is https://github.com/stellar-experimental/contract-wasms, which downloads mainnet's
contracts every day and lists, for each Wasm hash, the contracts seen running it. A contract
listed under two hashes had its code replaced. Two contracts belong to the same fleet here when
they went through the same two builds, and a fleet counts from ten contracts.

The lists come from daily downloads, so an upgrade that was replaced again on the same day, or
that happened before the downloads began, is missing.
"""
import collections
import itertools
import json
import pathlib
import subprocess
import sys
import tempfile

REPO = "https://github.com/stellar-experimental/contract-wasms"
COMMIT = "78a595f46a94c36010e5c4860e80db66d2f50adb"  # December 24, 2026
FLEET = 10


def download(folder):
    def git(*args):
        subprocess.run(["git", "-C", folder, *args], check=True, stdout=subprocess.DEVNULL)

    git("init", "-q")
    git("remote", "add", "origin", REPO)
    git("sparse-checkout", "set", "instances")
    git("fetch", "-q", "--depth", "1", "--filter=blob:none", "origin", COMMIT)
    git("checkout", "-q", "FETCH_HEAD")


def count(folder):
    builds = collections.defaultdict(set)  # contract -> the Wasm hashes it was seen on
    for file in pathlib.Path(folder, "instances").glob("*.json"):
        for contract in json.loads(file.read_text() or "[]"):
            builds[contract].add(file.stem)
    replaced = {c: b for c, b in builds.items() if len(b) > 1}

    moves = collections.defaultdict(set)  # two builds -> the contracts that ran both
    for contract, hashes in replaced.items():
        for pair in itertools.combinations(sorted(hashes), 2):
            moves[pair].add(contract)
    moves = {pair: members for pair, members in moves.items() if len(members) >= FLEET}

    # Moves that share a build are later upgrades of the same fleet.
    fleets = []
    for pair, members in moves.items():
        hashes, members = set(pair), set(members)
        for other in [f for f in fleets if f[0] & hashes]:
            fleets.remove(other)
            hashes |= other[0]
            members |= other[1]
        fleets.append((hashes, members))

    in_fleets = set().union(*(members for _, members in fleets))
    print(f"{len(builds):,} contracts, {len(replaced):,} of them had their code replaced")
    print(f"{len(in_fleets):,} of those went through the same two builds as at least {FLEET - 1} others")
    print(f"{len(fleets)} fleets:")
    for hashes, members in sorted(fleets, key=lambda f: (-len(f[1]), min(f[0]))):
        latest = max(sorted(hashes), key=lambda h: sum(h in builds[c] for c in members))
        print(f"  {len(members):4} contracts, {len(hashes)} builds, among them {latest[:8]}, e.g. {min(members)}")


if len(sys.argv) > 1:
    count(sys.argv[1])
else:
    with tempfile.TemporaryDirectory() as folder:
        download(folder)
        count(folder)
