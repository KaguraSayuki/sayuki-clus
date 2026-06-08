from __future__ import annotations

from dataclasses import asdict, dataclass
from datetime import datetime
import json
from pathlib import Path
import re
import subprocess

from .errors import SayukiClusError
from .xyz import Frame, read_xyz, write_xyz


@dataclass
class FrameRun:
    index: int
    workdir: str
    command: str
    status: int
    result_xyz: str | None


def _timestamp() -> str:
    return datetime.now().strftime("%Y%m%d-%H%M%S")


def _select_frames(frames: list[Frame], first: int | None) -> list[Frame]:
    if first is None or first == 0:
        return frames
    if first < 0:
        raise SayukiClusError("--first must be non-negative")
    return frames[:first]


def _extract_energy_from_log(text: str, pattern: str) -> float | None:
    match = re.search(pattern, text, flags=re.MULTILINE)
    if not match:
        return None
    group = match.group(1) if match.groups() else match.group(0)
    return float(group.replace("D", "E").replace("d", "E"))


def run_batch(
    *,
    input_path: str | Path = "traj.xyz",
    output_path: str | Path = "isomers.xyz",
    command_template: str,
    result_xyz: str = "input.xyz",
    work_root: str | Path | None = None,
    first: int | None = None,
    energy_regex: str | None = None,
) -> list[FrameRun]:
    frames = _select_frames(read_xyz(input_path), first)
    if not frames:
        raise SayukiClusError("no frames selected")

    root = Path(work_root) if work_root is not None else Path(".sayukiclus") / f"run-{_timestamp()}"
    root.mkdir(parents=True, exist_ok=True)

    collected_frames: list[Frame] = []
    runs: list[FrameRun] = []

    for offset, frame in enumerate(frames, start=1):
        frame_dir = root / f"frame_{offset:06d}"
        frame_dir.mkdir(parents=True, exist_ok=True)
        input_xyz = frame_dir / "input.xyz"
        write_xyz(input_xyz, [frame])

        command = command_template.format(
            input="input.xyz",
            output=result_xyz,
            index=offset,
            frame=offset,
            workdir=str(frame_dir),
        )
        completed = subprocess.run(
            command,
            cwd=frame_dir,
            shell=True,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            check=False,
        )
        log_text = completed.stdout or ""
        (frame_dir / "run.log").write_text(log_text, encoding="utf-8")

        resolved_result = frame_dir / result_xyz
        result_frame: Frame
        if resolved_result.exists():
            result_frames = read_xyz(resolved_result)
            result_frame = result_frames[0]
            result_frame.source_index = frame.source_index
        else:
            result_frame = frame

        if energy_regex is not None:
            energy = _extract_energy_from_log(log_text, energy_regex)
            if energy is not None:
                result_frame.energy_hartree = energy
                result_frame.comment = f"{result_frame.comment} E={energy:.12f}".strip()

        collected_frames.append(result_frame)
        runs.append(
            FrameRun(
                index=offset,
                workdir=str(frame_dir),
                command=command,
                status=completed.returncode,
                result_xyz=str(resolved_result) if resolved_result.exists() else None,
            )
        )

        if completed.returncode != 0:
            manifest_path = root / "manifest.json"
            manifest_path.write_text(json.dumps([asdict(run) for run in runs], indent=2), encoding="utf-8")
            raise SayukiClusError(f"frame {offset} command failed with status {completed.returncode}; see {frame_dir / 'run.log'}")

    write_xyz(output_path, collected_frames)
    (root / "manifest.json").write_text(json.dumps([asdict(run) for run in runs], indent=2), encoding="utf-8")
    return runs
