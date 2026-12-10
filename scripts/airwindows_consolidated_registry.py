#!/usr/bin/env python3
"""Airwindows Consolidated（CLAP）が選べる effect の期待リストを上流 source から作り、
`core-lib/examples/airwindows_consolidated_probe.rs` の実測結果と突き合わせる。

期待リストは airwin2rack の `src/ModuleAdd.h` の登録から、CLAP/JUCE 版が落とす物を除いた物:

- `whatText` が空の登録（`AirwinRegistry::registerAirwindow` が載せない）
- param 数が `nAWParams`（`src-juce/AWConsolidatedProcessor.h`、10）を超える登録
  （`AWConsolidatedAudioProcessor` の constructor が `filterAndRebuildRegistry` で消す）

param 名と既定値は `src/autogen_airwin/<名前>.cpp` の `getParameterName` と constructor の代入から読む。

    git clone --filter=blob:none --no-checkout https://github.com/baconpaul/airwin2rack.git <dir>
    git -C <dir> sparse-checkout set --no-cone /src/ModuleAdd.h '/src/autogen_airwin/*'
    git -C <dir> checkout <現物のビルドの commit>
    python scripts/airwindows_consolidated_registry.py expected <dir> expected.json --names names.txt --excluded-names excluded.txt \
        --table plugin-presets/src/airwindows_consolidated/effects.tsv
    cargo run --release -p cmrt-core --example airwindows_consolidated_probe -- <CLAP> names.txt probe.json
    cargo run --release -p cmrt-core --example airwindows_consolidated_probe -- <CLAP> excluded.txt probe_excluded.json
    python scripts/airwindows_consolidated_registry.py compare <dir> expected.json probe.json probe_excluded.json

compare は食い違いが 1 件でもあれば終了コード 1。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from pathlib import Path

N_AW_PARAMS = 10
C_STRING = r'"((?:[^"\\]|\\.)*)"'
REGISTER = re.compile(
    r"registerAirwindow\(\{" + C_STRING + r",\s*" + C_STRING + r",\s*(-?\d+),\s*(true|false),\s*"
    + C_STRING + r",\s*airwinconsolidated::(\w+)::kNumParameters,\s*" + C_STRING
    + r",.*?\},\s*(-?\d+),\s*\{([^}]*)\}\}\);"
)
# 実機の既定値は float、上流は double の literal なので、float の丸めぶんを許す。
TOLERANCE = 1e-6


def autogen(root: Path, name: str, extension: str) -> str:
    return (root / "src/autogen_airwin" / f"{name}.{extension}").read_text(
        encoding="utf-8", errors="replace"
    )


def param_keys(root: Path, name: str) -> list[str]:
    """`enum { kParamA, ..., kNumParameters }` の並び。"""
    header = autogen(root, name, "h")
    block = re.search(r"enum\s*\{([^}]*?)kNumParameters", header, re.S).group(1)
    block = re.sub(r"//[^\n]*", "", block)
    return [item.split("=")[0].strip() for item in block.split(",") if item.strip()]


def param_count(root: Path, name: str) -> int:
    header = autogen(root, name, "h")
    explicit = re.search(r"kNumParameters\s*=\s*(\d+)", header)
    return int(explicit.group(1)) if explicit else len(param_keys(root, name))


def upstream_params(root: Path, name: str) -> list[tuple[str | None, float | None]]:
    """`(param 名, 既定値)` を param の並び順に。読めない項目は None。"""
    cpp = autogen(root, name, "cpp")
    ctor = re.search(
        name + r"::" + name + r"\(audioMasterCallback[^{]*\{(.*?)\n\}", cpp, re.S
    ).group(1)
    assigned = dict(re.findall(r"^\s*(\w+)\s*=\s*([-0-9.]+)f?\s*;", ctor, re.M))
    getter = re.search(r"getParameter\(VstInt32 index\)\s*\{(.*?)\n\}", cpp, re.S).group(1)
    returned = dict(re.findall(r"case\s+(\w+)\s*:\s*return\s+([^;]+);", getter))
    namer = re.search(
        r"getParameterName\(VstInt32 index, char \*text\)\s*\{(.*?)\n\}", cpp, re.S
    ).group(1)
    names = dict(re.findall(r"case\s+(\w+)\s*:\s*vst_strncpy\s*\(text,\s*" + C_STRING, namer))
    params = []
    for key in param_keys(root, name):
        value = assigned.get(returned.get(key, "").strip())
        params.append((names.get(key), float(value) if value is not None else None))
    return params


def expected(args: argparse.Namespace) -> int:
    root = Path(args.checkout)
    text = (root / "src/ModuleAdd.h").read_text(encoding="utf-8")
    rows = []
    for line in text.splitlines():
        if "registerAirwindow" not in line:
            continue
        match = REGISTER.search(line)
        if not match:
            print(f"読めない登録: {line[:160]}", file=sys.stderr)
            return 1
        name, category, chris, mono, what, cls, _date, _ordering, collections = match.groups()
        count = param_count(root, cls)
        excluded = []
        if what == "":
            excluded.append("whatText が空")
        if count > N_AW_PARAMS:
            excluded.append(f"param {count} 個 > {N_AW_PARAMS}")
        rows.append({
            "name": name,
            "category": category,
            "catChrisOrdering": int(chris),
            "isMono": mono == "true",
            "nParams": count,
            "collections": re.findall(C_STRING, collections),
            "excluded": excluded,
        })
    selectable = [row["name"] for row in rows if not row["excluded"]]
    dropped = [row["name"] for row in rows if row["excluded"]]
    if args.table:
        table = []
        for row in rows:
            if row["excluded"]:
                continue
            defaults = []
            for index, (_, default) in enumerate(upstream_params(root, row["name"])):
                if default is None:
                    print(f"既定値を読めない: {row['name']} param {index}", file=sys.stderr)
                    return 1
                defaults.append(repr(default))
            table.append("\t".join([row["name"], row["category"], ",".join(defaults)]))
        with open(args.table, "w", encoding="utf-8", newline="\n") as out:
            out.write("\n".join(table) + "\n")
    Path(args.out).write_text(json.dumps(rows, indent=1), encoding="utf-8")
    if args.names:
        Path(args.names).write_text("\n".join(selectable) + "\n", encoding="utf-8")
    if args.excluded_names:
        Path(args.excluded_names).write_text("\n".join(dropped) + "\n", encoding="utf-8")
    print(f"登録 {len(rows)} / 期待 {len(selectable)} / 除外 {len(dropped)}")
    print(f"category {len({row['category'] for row in rows if not row['excluded']})} 種")
    return 0


def compare(args: argparse.Namespace) -> int:
    root = Path(args.checkout)
    rows = json.loads(Path(args.expected).read_text(encoding="utf-8"))
    probe = json.loads(Path(args.probe).read_text(encoding="utf-8"))
    problems: list[str] = []
    warnings: list[str] = []
    listed = [row for row in probe if row["listed"]]
    unknown = [row for row in probe if not row["listed"]]
    want = [row["name"] for row in rows if not row["excluded"]]
    got = [row["requested"] for row in listed]
    duplicated = [name for name, count in Counter(got).items() if count > 1]
    missing = sorted(set(want) - set(got))
    extra = sorted(set(got) - set(want))
    problems += [f"欠落: {name}" for name in missing]
    problems += [f"余分: {name}" for name in extra]
    problems += [f"重複: {name}" for name in duplicated]

    selected = 0
    carried = 0
    for row in listed:
        name = row["requested"]
        if row["load_error"] or row["readback"] != name:
            problems.append(
                f"選べない: {name} -> {row['readback']}（直前 {row['previous']}）{row['load_error'] or ''}"
            )
            continue
        selected += 1
        if row["process_error"] or not row["output_finite"]:
            # effect 側の未初期化の読み（ADClip9 の lastDryL など）で、まれに最初の block が
            # 非有限になる。選択の成否とは別なので、落とさずに並べる。
            warnings.append(f"出力が非有限: {name} {row['process_error'] or ''}")
        params = row["params"][:N_AW_PARAMS]
        upstream = upstream_params(root, name)
        active = [param for param in params if param["name"] != "-"]
        if len(active) != len(upstream) or any(p["name"] != "-" for p in params[len(upstream):]):
            problems.append(f"param 数: {name} 実機 {len(active)} / 上流 {len(upstream)}")
            continue
        for index, (up_name, up_default) in enumerate(upstream):
            param = params[index]
            if up_name is None or up_default is None:
                problems.append(f"上流を読めない: {name} param {index}")
                continue
            if param["name"] != up_name:
                problems.append(f"param 名: {name} {index} 実機 {param['name']!r} / 上流 {up_name!r}")
            if abs(param["default"] - up_default) > TOLERANCE:
                problems.append(
                    f"既定値: {name} {param['name']} 実機 {param['default']} / 上流 {up_default}"
                )
            if abs(param["value"] - param["default"]) > TOLERANCE:
                carried += 1
    for row in unknown:
        if row["readback"] != row["previous"]:
            problems.append(f"未知名 {row['requested']!r} で {row['readback']} に変わった")

    excluded_kept = 0
    if args.probe_excluded:
        for row in json.loads(Path(args.probe_excluded).read_text(encoding="utf-8")):
            if not row["listed"]:
                continue
            if row["readback"] == row["requested"]:
                problems.append(f"除外したはずの {row['requested']} が選べた")
            else:
                excluded_kept += 1

    print(f"期待 {len(want)} / 照合 {len(got)} / 読み戻し一致 {selected}")
    print(f"欠落 {len(missing)} / 余分 {len(extra)} / 重複 {len(duplicated)}")
    print(f"未知名 {len(unknown)} 件で直前の effect に留まったことを検出")
    if args.probe_excluded:
        print(f"除外した登録 {excluded_kept} 件は選べない（直前の effect に留まる）")
    print(f"state の awp_* が選んだ effect の既定値と違う値で残った param {carried} 個")
    for warning in warnings:
        print(f"警告: {warning}")
    for problem in problems:
        print(problem)
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    exp = sub.add_parser("expected")
    exp.add_argument("checkout")
    exp.add_argument("out")
    exp.add_argument("--names")
    exp.add_argument("--excluded-names")
    exp.add_argument("--table", help="plugin-presets が読む表（名前・category・param 既定値）の出力先")
    exp.set_defaults(run=expected)
    cmp = sub.add_parser("compare")
    cmp.add_argument("checkout")
    cmp.add_argument("expected")
    cmp.add_argument("probe")
    cmp.add_argument("probe_excluded", nargs="?")
    cmp.set_defaults(run=compare)
    args = parser.parse_args()
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
