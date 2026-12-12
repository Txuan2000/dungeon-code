#!/usr/bin/env python3
"""
Automated sequential Copilot CLI runner for PLAN_UI_REWORK.md.

Each step (T01..T36) runs in its own fresh short Copilot CLI session so context
stays small, focused, and deterministic. Progress and verification are enforced
by `dng-ai-hub plan` (cargo check + cargo test gate + markdown checkbox sync).

Examples:
    python scripts/copilot_plan_runner.py --dry-run
    python scripts/copilot_plan_runner.py --step T01
    python scripts/copilot_plan_runner.py --from T01 --to T05
    python scripts/copilot_plan_runner.py --max-steps 3 --model gpt-5
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parent.parent
DEFAULT_HUB_RELEASE = ROOT / "tools" / "ai_hub" / "target" / "release" / (
    "dng-ai-hub.exe" if os.name == "nt" else "dng-ai-hub"
)
DEFAULT_HUB_DEBUG = ROOT / "tools" / "ai_hub" / "target" / "debug" / (
    "dng-ai-hub.exe" if os.name == "nt" else "dng-ai-hub"
)


def find_hub_bin(explicit: str | None) -> str:
    if explicit:
        return explicit
    candidates = [p for p in (DEFAULT_HUB_RELEASE, DEFAULT_HUB_DEBUG) if p.exists()]
    if candidates:
        newest = max(candidates, key=lambda p: p.stat().st_mtime)
        return str(newest)
    found = shutil.which("dng-ai-hub")
    if found:
        return found
    raise FileNotFoundError(
        "dng-ai-hub binary not found. Build it first with: "
        "cargo build --release --manifest-path tools/ai_hub/Cargo.toml"
    )


def find_copilot_bin(explicit: str | None) -> str:
    if explicit:
        return explicit
    found = shutil.which("copilot")
    if found:
        return found
    raise FileNotFoundError(
        "`copilot` CLI not found on PATH. Install GitHub Copilot CLI or pass --copilot-bin."
    )


def run_hub(hub_bin: str, args: list[str], check: bool = True) -> subprocess.CompletedProcess[str]:
    cmd = [hub_bin, "--root", str(ROOT), *args]
    res = subprocess.run(cmd, cwd=str(ROOT), capture_output=True, text=True, encoding="utf-8", errors="replace")
    if check and res.returncode != 0:
        raise RuntimeError(
            f"Command failed ({res.returncode}): {' '.join(cmd)}\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    return res


def get_plan_status(hub_bin: str, plan_path: str) -> dict[str, Any]:
    res = run_hub(hub_bin, ["plan", "status", "--plan", plan_path])
    return json.loads(res.stdout)


def get_next_task(hub_bin: str, plan_path: str, task_id: str | None, peek: bool) -> dict[str, Any]:
    args = ["plan", "next", "--plan", plan_path]
    if task_id:
        args.extend(["--id", task_id])
    if peek:
        args.append("--peek")
    res = run_hub(hub_bin, args)
    return json.loads(res.stdout)


def build_single_step_prompt(payload: dict[str, Any], plan_path: str, retry_error: str | None = None) -> str:
    task = payload["task"]
    recent = payload.get("recent_sessions", [])
    reqs = "\n".join(
        f"  - [{'x' if r['checked'] else ' '}] {r['text']}"
        for r in task.get("requirements", [])
    )
    handoff_lines = []
    for s in recent[:3]:
        handoff_lines.append(f"- [{s.get('agent', '?')}] {s.get('summary', '')}")
    handoff_block = "\n".join(handoff_lines) if handoff_lines else "- (none yet)"

    retry_block = ""
    if retry_error:
        retry_block = (
            "\nPREVIOUS ATTEMPT FAILED VERIFICATION. FIX THESE EXACT ERRORS/WARNINGS:\n"
            f"```\n{retry_error}\n```\n"
        )

    return f"""Execute ONLY task {task['id']}: {task['title']} (from {plan_path}).

Phase: {task['phase']}
Target files / scope: {task['scope']}
What to implement:
{task['details']}

Mandatory acceptance criteria (ALL must be met):
{reqs}

Recent cross-agent handoff notes:
{handoff_block}
{retry_block}
Strict engineering & Liquid Glass rules:
1. Read `docs/ui_liquid_glass.md` and Part 2 of `{plan_path}` if you need UI palette/material details.
2. Use `dng_symbols` / `dng_read_slice` / `dng_edit_exact` (from `dng-ai-hub` MCP) or edit only the relevant files cleanly.
3. Keep `#![forbid(unsafe_code)]` in `crates/app/src/lib.rs` and produce ZERO compiler warnings.
4. Implement ONLY {task['id']}; do not jump ahead to later tasks.
5. Before finishing, call `dng_plan_complete` (with `id: "{task['id']}"`, `plan: "{plan_path}"`, `agent: "copilot"`, concise `summary`, and modified `files`) or run `dng-ai-hub plan complete {task['id']}`. Do not stop until verification passes cleanly.
"""


def invoke_copilot(
    copilot_bin: str,
    prompt: str,
    model: str | None,
    log_file: Path,
    timeout_secs: int,
) -> int:
    cmd = [
        copilot_bin,
        "-p",
        prompt,
        "--add-dir",
        str(ROOT),
        "--allow-all",
        "--no-ask-user",
    ]
    mcp_cfg = ROOT / ".vscode" / "mcp.json"
    if mcp_cfg.exists():
        cmd.extend(["--additional-mcp-config", f"@{mcp_cfg}"])
    if model:
        cmd.extend(["--model", model])

    proc = subprocess.run(
        cmd,
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout_secs,
    )
    log_file.parent.mkdir(parents=True, exist_ok=True)
    with log_file.open("w", encoding="utf-8") as fh:
        fh.write(f"$ {' '.join(cmd[:-1])} <prompt>\n")
        fh.write(f"EXIT: {proc.returncode}\n\n=== STDOUT ===\n{proc.stdout}\n\n=== STDERR ===\n{proc.stderr}\n")
    return proc.returncode


def task_num(task_id: str) -> int:
    digits = "".join(ch for ch in task_id if ch.isdigit())
    return int(digits) if digits else 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Run PLAN_UI_REWORK.md steps sequentially with GitHub Copilot CLI.")
    parser.add_argument("--plan", default="PLAN_UI_REWORK.md", help="Relative path to plan markdown")
    parser.add_argument("--step", help="Run only a specific task ID (e.g. T01)")
    parser.add_argument("--from", dest="from_id", help="Start from task ID (inclusive, e.g. T01)")
    parser.add_argument("--to", dest="to_id", help="Stop after task ID (inclusive, e.g. T10)")
    parser.add_argument("--max-steps", type=int, default=0, help="Max number of steps to run in this batch (0 = unlimited)")
    parser.add_argument("--max-retries", type=int, default=1, help="Retries per step if verification fails")
    parser.add_argument("--timeout", type=int, default=900, help="Seconds per Copilot session (default 900)")
    parser.add_argument("--model", help="Optional Copilot model override")
    parser.add_argument("--allow-warnings", action="store_true", help="Allow compiler warnings in verification gate")
    parser.add_argument("--hub-bin", help="Explicit path to dng-ai-hub binary")
    parser.add_argument("--copilot-bin", help="Explicit path to copilot CLI binary")
    parser.add_argument("--dry-run", action="store_true", help="Print next task & generated prompt without calling Copilot")
    args = parser.parse_args()

    hub_bin = find_hub_bin(args.hub_bin)
    copilot_bin = None if args.dry_run else find_copilot_bin(args.copilot_bin)
    logs_dir = ROOT / ".dng" / "copilot_runs"

    steps_executed = 0
    while True:
        if args.max_steps > 0 and steps_executed >= args.max_steps:
            print(f"[runner] Reached --max-steps={args.max_steps}. Stopping cleanly.")
            break

        status = get_plan_status(hub_bin, args.plan)
        if args.step:
            target_id = args.step.upper()
            matching = [t for t in status["tasks"] if t["id"].upper() == target_id]
            if not matching:
                print(f"[runner] Task {target_id} not found.", file=sys.stderr)
                return 2
            if matching[0]["status"] == "done" and not args.dry_run:
                print(f"[runner] Task {target_id} is already done.")
                break
        else:
            next_brief = status.get("next_task")
            if not next_brief:
                print(f"[runner] All {status['total']} tasks in {args.plan} are DONE!")
                break
            target_id = next_brief["id"]
            if args.from_id and task_num(target_id) < task_num(args.from_id):
                # Find first unfinished task >= from_id
                candidates = [
                    t["id"]
                    for t in status["tasks"]
                    if t["status"] != "done" and task_num(t["id"]) >= task_num(args.from_id)
                ]
                if not candidates:
                    print("[runner] No pending tasks matching --from filter.")
                    break
                target_id = candidates[0]
            if args.to_id and task_num(target_id) > task_num(args.to_id):
                print(f"[runner] Next task {target_id} exceeds --to={args.to_id}. Stopping cleanly.")
                break

        payload = get_next_task(hub_bin, args.plan, target_id, peek=args.dry_run)
        task = payload.get("task")
        if not task:
            print("[runner] No pending task returned.")
            break

        print(
            f"\n[runner] === Step {task['id']}: {task['title']} "
            f"({status['done']}/{status['total']} done) ==="
        )
        prompt = build_single_step_prompt(payload, args.plan)

        if args.dry_run:
            print("[dry-run] Would invoke copilot with prompt:\n")
            print(prompt)
            break

        assert copilot_bin is not None
        succeeded = False
        retry_error: str | None = None

        for attempt in range(1, args.max_retries + 2):
            cur_prompt = (
                prompt
                if attempt == 1
                else build_single_step_prompt(payload, args.plan, retry_error=retry_error)
            )
            log_path = logs_dir / f"{task['id']}_attempt{attempt}.log"
            t0 = time.time()
            print(f"[runner] Launching fresh Copilot session for {task['id']} (attempt {attempt})...")
            code = invoke_copilot(copilot_bin, cur_prompt, args.model, log_path, args.timeout)
            elapsed = time.time() - t0
            print(f"[runner] Copilot exited ({code}) in {elapsed:.1f}s. Log: {log_path}")

            # Independent verification gate via dng-ai-hub
            complete_args = [
                "plan",
                "complete",
                task["id"],
                "--plan",
                args.plan,
                "--agent",
                "copilot",
                "--summary",
                f"Completed {task['id']}: {task['title']} via copilot_plan_runner",
            ]
            if args.allow_warnings:
                complete_args.append("--allow-warnings")

            vres = run_hub(hub_bin, complete_args, check=False)
            if vres.returncode == 0:
                print(f"[runner] PASS: {task['id']} verified and marked done.")
                succeeded = True
                break

            retry_error = (vres.stdout + "\n" + vres.stderr)[-3000:]
            print(f"[runner] FAIL: verification failed for {task['id']} (attempt {attempt}).")

        if not succeeded:
            run_hub(
                hub_bin,
                [
                    "plan",
                    "fail",
                    task["id"],
                    "--plan",
                    args.plan,
                    "--reason",
                    "Failed verification after Copilot retries; see .dng/copilot_runs logs",
                ],
                check=False,
            )
            print(f"[runner] Halting at {task['id']} so you can inspect {logs_dir}.", file=sys.stderr)
            return 1

        steps_executed += 1
        if args.step:
            break

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
