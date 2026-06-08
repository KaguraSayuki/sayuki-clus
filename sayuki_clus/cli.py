from __future__ import annotations

import argparse
from pathlib import Path
import sys

from .errors import SayukiClusError
from .isostat import run_isostat, summary_table
from .runner import run_batch


def _split_energy_keys(raw: str | None) -> list[str] | None:
    if raw is None:
        return None
    keys = [item.strip() for item in raw.replace(",", " ").split() if item.strip()]
    return keys or None


def cmd_isostat(args: argparse.Namespace) -> int:
    result = run_isostat(
        args.input,
        args.output,
        geom_threshold=args.geom_thresh,
        energy_threshold_kcal=args.energy_thresh,
        temperature=args.temperature,
        top=args.top,
        energy_keys=_split_energy_keys(args.energy_key),
    )
    if args.summary_json:
        Path(args.summary_json).write_text(result.to_json_text(), encoding="utf-8")
    if not args.quiet:
        sys.stdout.write(summary_table(result))
        sys.stdout.write(f"\nWrote {args.output}\n")
    return 0


def cmd_run(args: argparse.Namespace) -> int:
    runs = run_batch(
        input_path=args.input,
        output_path=args.output,
        command_template=args.command,
        result_xyz=args.result_xyz,
        work_root=args.workdir,
        first=args.first,
        energy_regex=args.energy_regex,
    )
    if not args.quiet:
        sys.stdout.write(f"Completed {len(runs)} frame job(s)\n")
        sys.stdout.write(f"Wrote {args.output}\n")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="sayukiclus",
        description="Directory-independent conformer and cluster workflow tools.",
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    iso = subparsers.add_parser("isostat", help="deduplicate and sort multi-frame XYZ structures")
    iso.add_argument("-i", "--input", default="isomers.xyz", help="input multi-frame XYZ file")
    iso.add_argument("-o", "--output", default="cluster.xyz", help="output clustered XYZ file")
    iso.add_argument("--geom-thresh", type=float, default=0.1, help="geometry threshold in Angstrom")
    iso.add_argument("--energy-thresh", type=float, default=0.25, help="energy threshold in kcal/mol")
    iso.add_argument("-T", "--temperature", type=float, default=298.15, help="Boltzmann temperature in K")
    iso.add_argument("--top", type=int, default=None, help="keep only the first N clusters after energy sorting")
    iso.add_argument("--energy-key", default=None, help="comma/space separated comment keys used as energy labels")
    iso.add_argument("--summary-json", default=None, help="optional JSON summary output path")
    iso.add_argument("-q", "--quiet", action="store_true", help="suppress table output")
    iso.set_defaults(func=cmd_isostat)

    run = subparsers.add_parser("run", help="split traj.xyz, run an external command per frame, collect isomers.xyz")
    run.add_argument("-i", "--input", default="traj.xyz", help="input multi-frame XYZ file")
    run.add_argument("-o", "--output", default="isomers.xyz", help="output multi-frame XYZ file")
    run.add_argument("--command", required=True, help="shell command run in each frame directory")
    run.add_argument("--result-xyz", default="input.xyz", help="XYZ file produced by each frame command")
    run.add_argument("--workdir", default=None, help="work root; defaults to .sayukiclus/run-<timestamp>")
    run.add_argument("--first", type=int, default=None, help="only process the first N frames")
    run.add_argument("--energy-regex", default=None, help="regex with one capture group extracting Hartree energy from run.log")
    run.add_argument("-q", "--quiet", action="store_true", help="suppress status output")
    run.set_defaults(func=cmd_run)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except SayukiClusError as exc:
        print(f"sayukiclus: {exc}", file=sys.stderr)
        return 1
