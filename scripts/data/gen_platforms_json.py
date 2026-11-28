#!/usr/bin/env python3
"""Generates the repo root's platforms.json: GRID's own platform catalog.

Usage (nothing is imported from the RomM checkouts; their lists are parsed):

    python3 -I scripts/data/gen_platforms_json.py \\
        <romm-5.5.0-beta.1-checkout> <grid-repo> <romm-5.4.1-checkout>

Each platform's `name` is RomM's default name for its slug, resolved the way
RomM 5.5.0-beta.1 resolves it (`backend/handler/metadata/platform_names.py`
`resolve_platform_name`): the first provider list with a name, in the order
IGDB (or its platform-versions list), ScreenScraper, MobyGames,
RetroAchievements, LaunchBox, Hasheous, TGDB, Flashpoint, HLTB; else the slug
in title case. As in RomM, IGDB gives an arcade board it does not list no
name, and a provider with no entry of its own for an arcade platform uses its
Arcade entry (`backend/utils/arcade_platforms.py` `arcade_fallbacks`). The
lists are read with `ast`, never executed. No name is typed by hand, except
for the folder slugs RomM serves as unidentified platforms (UNIDENTIFIED).
`aliases` are the other providers' names for the slug, minus any name
another catalog platform also goes by.

Which slugs: every slug of platform-emulators.json and
romm-platform-cores.json, every arcade platform of RomM 5.5
(`ARCADE_PLATFORMS`), plus the systems GRID has an emulator profile for but
no slug file names (PICO-8 `pico`, Sega Model 3 `model3`) and the Sega Pico
(`sega-pico`). RETIRED are the arcade board slugs RomM 5.5 folds into
`arcade` (`backend/alembic/versions/0155_retired_arcade_slugs.py`): RomM
5.0-5.4 servers still send them, so they keep their rows, named from the
5.4.1 checkout. `slug_aliases` are slugs RomM does not have that older data
used for the same platform (IGDB's `ps4--1`, the folder names `sg-1000` and
`x68000`).
"""
import ast
import json
import os
import sys

ROMM, GRID, ROMM_OLD = sys.argv[1], sys.argv[2], sys.argv[3]
VERSION, OLD_VERSION = "5.5.0-beta.1", "5.4.1"

PROVIDERS = [
    ("igdb", "adapters/services/igdb.py", "IGDB_PLATFORM_LIST"),
    ("ss", "handler/metadata/ss_handler.py", "SCREENSAVER_PLATFORM_LIST"),
    ("moby", "handler/metadata/moby_handler.py", "MOBYGAMES_PLATFORM_LIST"),
    ("ra", "handler/metadata/ra_handler.py", "RA_PLATFORM_LIST"),
    ("lb", "handler/metadata/launchbox_handler/platforms.py", "LAUNCHBOX_PLATFORM_LIST"),
    ("hasheous", "handler/metadata/hasheous_handler.py", "HASHEOUS_PLATFORM_LIST"),
    ("tgdb", "handler/metadata/tgdb_handler.py", "TGDB_PLATFORM_LIST"),
    ("fp", "handler/metadata/flashpoint_handler.py", "FLASHPOINT_PLATFORM_LIST"),
    ("hltb", "handler/metadata/hltb_handler.py", "HLTB_PLATFORM_LIST"),
]

EXTRA_SLUGS = ["pico", "model3", "sega-pico"]
RETIRED = ["cps1", "cps2", "cps3", "model1", "system16", "system32", "system-32"]
SLUG_ALIASES = {"ps4": ["ps4--1"], "sg1000": ["sg-1000"], "sharp-x68000": ["x68000"]}
# Folder slugs RomM 5.5 no longer folds into another platform (`sgb` was
# `gbc` in 5.4): a server sends them as unidentified platforms, so no
# provider list names them.
UNIDENTIFIED = {"sgb": "Super Game Boy"}


class Checkout:
    """One RomM checkout's slug and provider lists, parsed with `ast`."""

    def __init__(self, root):
        self.backend = os.path.join(root, "backend")
        self.ups = self.universal_slugs()
        self.sets = self.arcade_sets()
        self.duplicates = self.duplicate_slugs()
        self.versions = self.load("adapters/services/igdb.py", "IGDB_PLATFORM_VERSIONS")
        self.lists = {name: self.load(rel, var) for name, rel, var in PROVIDERS}

    def path(self, rel):
        return os.path.join(self.backend, rel)

    def read(self, rel):
        with open(self.path(rel), encoding="utf-8") as f:
            return f.read()

    def universal_slugs(self):
        out = {}
        for node in ast.walk(ast.parse(self.read("utils/platform_slugs.py"))):
            if isinstance(node, ast.ClassDef) and node.name == "UniversalPlatformSlug":
                for stmt in node.body:
                    if isinstance(stmt, ast.Assign):
                        out[stmt.targets[0].id] = stmt.value.value
        return out

    def slug_of(self, node):
        if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name):
            if node.value.id in ("UPS", "UniversalPlatformSlug"):
                return self.ups[node.attr]
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            return node.value
        return None

    def arcade_sets(self):
        """`utils/arcade_platforms.py`'s named slug sets (none before 5.5)."""
        rel = "utils/arcade_platforms.py"
        if not os.path.exists(self.path(rel)):
            return {}
        sets = {}
        for node in ast.parse(self.read(rel)).body:
            if isinstance(node, ast.AnnAssign):
                target = node.target
            elif isinstance(node, ast.Assign):
                target = node.targets[0]
            else:
                continue
            if not isinstance(target, ast.Name) or node.value is None:
                continue
            found = set()
            for sub in ast.walk(node.value):
                if isinstance(sub, ast.Attribute):
                    slug = self.slug_of(sub)
                    if slug:
                        found.add(slug)
                elif isinstance(sub, ast.Name) and sub.id in sets:
                    found |= sets[sub.id]
            sets[target.id] = found
        return sets

    def duplicate_slugs(self):
        for node in ast.parse(self.read("utils/platform_slugs.py")).body:
            if (
                isinstance(node, ast.AnnAssign)
                and getattr(node.target, "id", None) == "DUPLICATE_PLATFORM_SLUGS"
            ):
                return [tuple(self.slug_of(e) for e in pair.elts) for pair in node.value.elts]
        return []

    @staticmethod
    def entry(value):
        entry = {}
        if isinstance(value, ast.Dict):
            for k, v in zip(value.keys, value.values):
                if not isinstance(k, ast.Constant):
                    continue
                try:
                    entry[k.value] = ast.literal_eval(v)
                except ValueError:
                    entry[k.value] = None
        return entry

    def load(self, rel, var):
        """`var`'s literal entries, then its module-level updates in file
        order: `var |= {UPS.X: var["key"], ...}`, `var |= arcade_fallbacks(var[,
        SET])` (or Hasheous's comprehension over it), and
        `fill_duplicate_slugs(var)`."""
        out = None
        for node in ast.parse(self.read(rel)).body:
            if isinstance(node, ast.AnnAssign) and getattr(node.target, "id", None) == var:
                out = {}
                for key, value in zip(node.value.keys, node.value.values):
                    slug = self.slug_of(key)
                    if slug is not None:
                        out[slug] = self.entry(value)
            elif out is None:
                continue
            elif isinstance(node, ast.AugAssign) and getattr(node.target, "id", None) == var:
                value = node.value
                if isinstance(value, ast.Dict):
                    for key, item in zip(value.keys, value.values):
                        slug = self.slug_of(key)
                        if isinstance(item, ast.Subscript):
                            out[slug] = dict(out[ast.literal_eval(item.slice)])
                        else:
                            out[slug] = self.entry(item)
                    continue
                calls = [
                    n
                    for n in ast.walk(value)
                    if isinstance(n, ast.Call) and getattr(n.func, "id", None) == "arcade_fallbacks"
                ]
                if not calls:
                    raise SystemExit(f"unknown update of {var} in {rel}")
                args = calls[0].args
                name = args[1].id if len(args) > 1 else "ARCADE_PLATFORMS"
                arcade = out[self.ups["ARCADE"]]
                for slug in self.sets[name]:
                    out.setdefault(slug, arcade)
            elif (
                isinstance(node, ast.Expr)
                and isinstance(node.value, ast.Call)
                and getattr(node.value.func, "id", None) == "fill_duplicate_slugs"
                and getattr(node.value.args[0], "id", None) == var
            ):
                for slug, duplicate in self.duplicates:
                    if slug in out:
                        out.setdefault(duplicate, out[slug])
                    elif duplicate in out:
                        out[slug] = out[duplicate]
        if out is None:
            raise SystemExit(f"{var} not found in {rel}")
        return out

    def provider_names(self, slug):
        names = []
        for name, _, _ in PROVIDERS:
            if name == "igdb" and slug not in self.lists["igdb"]:
                # A version's name; an arcade board IGDB does not list has none.
                found = (self.versions.get(slug) or {}).get("name")
            else:
                found = (self.lists[name].get(slug) or {}).get("name")
            if found:
                names.append(found)
        return names

    def resolve(self, slug):
        names = self.provider_names(slug)
        return names[0] if names else slug.replace("-", " ").title()


def main():
    new, old = Checkout(ROMM), Checkout(ROMM_OLD)
    arcade = new.sets.get("ARCADE_PLATFORMS")
    if not arcade:
        raise SystemExit(f"no ARCADE_PLATFORMS: {ROMM} is not a RomM {VERSION} checkout")
    with open(os.path.join(GRID, "platform-emulators.json"), encoding="utf-8") as f:
        recommended = json.load(f)["recommended"]
    with open(os.path.join(GRID, "romm-platform-cores.json"), encoding="utf-8") as f:
        cores = json.load(f)
    aliased = {a for v in SLUG_ALIASES.values() for a in v}
    wanted = set(recommended) | set(cores) | set(EXTRA_SLUGS) | arcade | set(RETIRED)
    slugs = sorted(wanted - aliased)

    universal, old_universal = set(new.ups.values()), set(old.ups.values())
    for slug in RETIRED:
        if slug in universal or slug not in old_universal:
            raise SystemExit(f"{slug} is not a slug RomM {VERSION} retired")
    for slug in UNIDENTIFIED:
        if slug in universal:
            raise SystemExit(f"RomM {VERSION} identifies {slug}: drop it from UNIDENTIFIED")
    missing = [
        s for s in slugs if s not in universal and s not in RETIRED and s not in UNIDENTIFIED
    ]
    if missing:
        raise SystemExit(f"not RomM {VERSION} slugs: {missing}")

    rows = []
    for slug in slugs:
        if slug in UNIDENTIFIED:
            name, names = UNIDENTIFIED[slug], []
        else:
            checkout = old if slug in RETIRED else new
            name, names = checkout.resolve(slug), checkout.provider_names(slug)
        others = []
        for alt in names:
            if alt != name and alt not in others:
                others.append(alt)
        rows.append({"slug": slug, "name": name, "aliases": others})

    # An alias another platform also goes by (as its name or an alias) would
    # send a config key to the wrong slug: drop it from every platform.
    seen = {}
    for row in rows:
        for n in [row["name"], *row["aliases"]]:
            seen.setdefault(n.casefold(), set()).add(row["slug"])
    for row in rows:
        row["aliases"] = [a for a in row["aliases"] if len(seen[a.casefold()]) == 1]
        if row["slug"] in SLUG_ALIASES:
            row["slug_aliases"] = SLUG_ALIASES[row["slug"]]
    names = [row["name"].casefold() for row in rows]
    dupes = sorted({n for n in names if names.count(n) > 1})
    if dupes:
        raise SystemExit(f"two catalog platforms resolve to one name: {dupes}")

    out = {
        "_comment": (
            "GRID's platform catalog (romm-storefront-plan 0.9), generated by "
            "scripts/data/gen_platforms_json.py; do not edit by hand. Each name is "
            f"RomM {VERSION}'s default platform name for the slug, resolved as RomM's "
            "backend/handler/metadata/platform_names.py resolve_platform_name does from "
            "the provider lists in backend/adapters/services/igdb.py and "
            "backend/handler/metadata/*.py; the arcade board slugs RomM 5.5 retired "
            f"({', '.join(RETIRED)}) are named from tag {OLD_VERSION}, and "
            f"{', '.join(UNIDENTIFIED)} (folders RomM leaves unidentified) by GRID. "
            f"Source: RomM (https://github.com/rommapp/romm), tag {VERSION}, "
            "licensed AGPL-3.0. aliases are the other providers' names; "
            "slug_aliases are slugs older data used for the same platform."
        ),
        "source": {
            "project": "RomM",
            "url": "https://github.com/rommapp/romm",
            "version": VERSION,
            "retired_slugs_version": OLD_VERSION,
            "paths": [
                "backend/utils/platform_slugs.py",
                "backend/utils/arcade_platforms.py",
                "backend/handler/metadata/platform_names.py",
            ],
            "license": "AGPL-3.0",
        },
        "platforms": rows,
    }
    with open(os.path.join(GRID, "platforms.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(f"{len(rows)} platforms")


main()
