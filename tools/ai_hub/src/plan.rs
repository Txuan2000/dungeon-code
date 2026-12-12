use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::config::WorkspacePaths;

pub const DEFAULT_PLAN_PATH: &str = "PLAN_UI_REWORK.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    InProgress,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanTask {
    pub id: String,
    pub title: String,
    pub phase: String,
    pub scope: String,
    pub details: String,
    pub requirements: Vec<RequirementItem>,
    pub status: TaskStatus,
    pub start_line: usize,
    pub end_line: usize,
    pub last_error: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequirementItem {
    pub checked: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlanStateFile {
    pub plan_path: String,
    pub tasks: BTreeMap<String, StoredTaskState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredTaskState {
    pub status: TaskStatus,
    pub last_error: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanStatusSummary {
    pub plan_path: String,
    pub total: usize,
    pub done: usize,
    pub in_progress: usize,
    pub failed: usize,
    pub pending: usize,
    pub percent_done: f64,
    pub current_task: Option<TaskBrief>,
    pub next_task: Option<TaskBrief>,
    pub tasks: Vec<TaskBrief>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskBrief {
    pub id: String,
    pub title: String,
    pub phase: String,
    pub status: TaskStatus,
    pub requirements_checked: usize,
    pub requirements_total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub passed: bool,
    pub warnings_count: usize,
    pub errors_count: usize,
    pub allow_warnings: bool,
    pub checks: Vec<CheckCommandResult>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckCommandResult {
    pub command: String,
    pub exit_code: i32,
    pub warnings: usize,
    pub errors: usize,
    pub tail_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompleteReport {
    pub id: String,
    pub marked_done: bool,
    pub plan_updated: bool,
    pub verify: Option<VerifyReport>,
    pub message: String,
}

pub fn parse_plan_tasks(paths: &WorkspacePaths, plan_rel: &str) -> Result<Vec<PlanTask>> {
    let full = paths.resolve_safe_path(plan_rel, false)?;
    let raw = fs::read_to_string(&full)
        .with_context(|| format!("read plan file {}", full.display()))?;
    let state = load_state(paths, plan_rel).unwrap_or_default();
    parse_plan_markdown(&raw, &state)
}

pub fn parse_plan_markdown(raw: &str, state: &PlanStateFile) -> Result<Vec<PlanTask>> {
    let phase_re = Regex::new(r"^###\s+(.+)$")?;
    let task_re = Regex::new(r"^####\s+(T\d+):\s*(.+)$")?;
    let req_re = Regex::new(r"^\s*-\s+\[([ xX])\]\s*(.+)$")?;

    let lines: Vec<&str> = raw.lines().collect();
    let mut current_phase = String::new();
    let mut tasks = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i].trim_end();
        if let Some(cap) = phase_re.captures(line) {
            current_phase = cap[1].trim().to_string();
            i += 1;
            continue;
        }
        if let Some(cap) = task_re.captures(line) {
            let id = cap[1].trim().to_string();
            let title = cap[2].trim().to_string();
            let start_line = i + 1;
            i += 1;

            let mut scope = String::new();
            let mut details = String::new();
            let mut requirements = Vec::new();
            let mut in_requirements = false;

            while i < lines.len() {
                let cur = lines[i].trim_end();
                if task_re.is_match(cur) || phase_re.is_match(cur) || cur.starts_with("---"){
                    break;
                }
                let trimmed = cur.trim();
                if let Some(rest) = trimmed.strip_prefix("- **Phạm vi**:") {
                    scope = rest.trim().to_string();
                    in_requirements = false;
                } else if let Some(rest) = trimmed.strip_prefix("- **Việc cần làm**:") {
                    details = rest.trim().to_string();
                    in_requirements = false;
                } else if trimmed.starts_with("- **Yêu cầu bắt buộc**:") {
                    in_requirements = true;
                } else if in_requirements {
                    if let Some(rcap) = req_re.captures(cur) {
                        let checked = rcap[1].eq_ignore_ascii_case("x");
                        requirements.push(RequirementItem {
                            checked,
                            text: rcap[2].trim().to_string(),
                        });
                    } else if !trimmed.is_empty() {
                        // Sub-item under a requirement (e.g. numbered checklist items in T36)
                        requirements.push(RequirementItem {
                            checked: false,
                            text: trimmed.to_string(),
                        });
                    }
                }
                i += 1;
            }

            let end_line = i;
            let all_checked = !requirements.is_empty()
                && requirements
                    .iter()
                    .filter(|r| !r.text.chars().next().is_some_and(|c| c.is_ascii_digit()))
                    .all(|r| r.checked);

            let stored = state.tasks.get(&id);
            let status = if all_checked {
                TaskStatus::Done
            } else if let Some(s) = stored {
                s.status
            } else {
                TaskStatus::Pending
            };

            tasks.push(PlanTask {
                id,
                title,
                phase: current_phase.clone(),
                scope,
                details,
                requirements,
                status,
                start_line,
                end_line,
                last_error: stored.and_then(|s| s.last_error.clone()),
                updated_at: stored.map(|s| s.updated_at.clone()),
            });
            continue;
        }
        i += 1;
    }

    Ok(tasks)
}

pub fn plan_status(paths: &WorkspacePaths, plan_rel: &str) -> Result<PlanStatusSummary> {
    let tasks = parse_plan_tasks(paths, plan_rel)?;
    let total = tasks.len();
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
    let in_progress = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::InProgress)
        .count();
    let failed = tasks.iter().filter(|t| t.status == TaskStatus::Failed).count();
    let pending = tasks.iter().filter(|t| t.status == TaskStatus::Pending).count();
    let percent_done = if total == 0 {
        0.0
    } else {
        ((done as f64 / total as f64) * 1000.0).round() / 10.0
    };

    let to_brief = |t: &PlanTask| TaskBrief {
        id: t.id.clone(),
        title: t.title.clone(),
        phase: t.phase.clone(),
        status: t.status,
        requirements_checked: t.requirements.iter().filter(|r| r.checked).count(),
        requirements_total: t.requirements.len(),
    };

    let current_task = tasks
        .iter()
        .find(|t| t.status == TaskStatus::InProgress)
        .map(to_brief);
    let next_task = tasks
        .iter()
        .find(|t| matches!(t.status, TaskStatus::InProgress | TaskStatus::Failed | TaskStatus::Pending))
        .map(to_brief);

    let briefs = tasks.iter().map(to_brief).collect();
    Ok(PlanStatusSummary {
        plan_path: plan_rel.to_string(),
        total,
        done,
        in_progress,
        failed,
        pending,
        percent_done,
        current_task,
        next_task,
        tasks: briefs,
    })
}

pub fn get_next_or_specific_task(
    paths: &WorkspacePaths,
    plan_rel: &str,
    task_id: Option<&str>,
    mark_in_progress: bool,
) -> Result<Option<PlanTask>> {
    let mut tasks = parse_plan_tasks(paths, plan_rel)?;
    let target_idx = match task_id {
        Some(id) => tasks
            .iter()
            .position(|t| t.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| anyhow::anyhow!("task '{id}' not found in {plan_rel}"))?,
        None => {
            let Some(idx) = tasks
                .iter()
                .position(|t| matches!(t.status, TaskStatus::InProgress | TaskStatus::Failed | TaskStatus::Pending))
            else {
                return Ok(None);
            };
            idx
        }
    };

    if mark_in_progress && tasks[target_idx].status != TaskStatus::Done {
        let id = tasks[target_idx].id.clone();
        set_task_state(paths, plan_rel, &id, TaskStatus::InProgress, None)?;
        tasks[target_idx].status = TaskStatus::InProgress;
        tasks[target_idx].last_error = None;
    }

    Ok(Some(tasks.remove(target_idx)))
}

pub fn verify_task_checks(
    paths: &WorkspacePaths,
    task_id: Option<&str>,
    allow_warnings: bool,
) -> Result<VerifyReport> {
    let is_final_workspace_step = task_id.is_some_and(|id| id.eq_ignore_ascii_case("T36"));
    let mut commands: Vec<(&str, Vec<&str>)> = if is_final_workspace_step {
        vec![
            ("cargo", vec!["check", "--workspace", "--message-format=short"]),
            ("cargo", vec!["clippy", "-p", "dng-app", "--message-format=short"]),
            ("cargo", vec!["test", "--workspace"]),
        ]
    } else {
        vec![
            ("cargo", vec!["check", "-p", "dng-app", "--message-format=short"]),
            ("cargo", vec!["test", "-p", "dng-app"]),
        ]
    };

    // Always verify workspace compiles cleanly if syntax/search/terminal crates were touched
    if let Some(id) = task_id {
        let upper = id.to_ascii_uppercase();
        if matches!(upper.as_str(), "T25" | "T30" | "T33") {
            commands.push(("cargo", vec!["test", "-p", "dng-syntax", "-p", "dng-search", "-p", "dng-terminal"]));
        }
    }

    let mut checks = Vec::new();
    let mut total_warnings = 0usize;
    let mut total_errors = 0usize;
    let mut all_exit_ok = true;

    for (prog, args) in commands {
        let res = run_cargo_check(&paths.root, prog, &args)?;
        total_warnings += res.warnings;
        total_errors += res.errors;
        if res.exit_code != 0 {
            all_exit_ok = false;
        }
        checks.push(res);
    }

    let passed = all_exit_ok && total_errors == 0 && (allow_warnings || total_warnings == 0);
    Ok(VerifyReport {
        passed,
        warnings_count: total_warnings,
        errors_count: total_errors,
        allow_warnings,
        checks,
    })
}

pub fn complete_task(
    paths: &WorkspacePaths,
    plan_rel: &str,
    task_id: &str,
    skip_verify: bool,
    allow_warnings: bool,
) -> Result<CompleteReport> {
    let tasks = parse_plan_tasks(paths, plan_rel)?;
    let Some(task) = tasks.iter().find(|t| t.id.eq_ignore_ascii_case(task_id)) else {
        bail!("task '{task_id}' not found in {plan_rel}");
    };
    let canonical_id = task.id.clone();

    let verify = if skip_verify {
        None
    } else {
        let v = verify_task_checks(paths, Some(&canonical_id), allow_warnings)?;
        if !v.passed {
            let err_summary = format!(
                "Verification failed: {} error(s), {} warning(s)",
                v.errors_count, v.warnings_count
            );
            set_task_state(
                paths,
                plan_rel,
                &canonical_id,
                TaskStatus::Failed,
                Some(err_summary.clone()),
            )?;
            return Ok(CompleteReport {
                id: canonical_id,
                marked_done: false,
                plan_updated: false,
                verify: Some(v),
                message: err_summary,
            });
        }
        Some(v)
    };

    let plan_updated = update_markdown_checkboxes(paths, plan_rel, &canonical_id, true)?;
    set_task_state(paths, plan_rel, &canonical_id, TaskStatus::Done, None)?;

    Ok(CompleteReport {
        id: canonical_id,
        marked_done: true,
        plan_updated,
        verify,
        message: "Task verified and marked complete".to_string(),
    })
}

pub fn fail_task(paths: &WorkspacePaths, plan_rel: &str, task_id: &str, reason: &str) -> Result<()> {
    let tasks = parse_plan_tasks(paths, plan_rel)?;
    let Some(task) = tasks.iter().find(|t| t.id.eq_ignore_ascii_case(task_id)) else {
        bail!("task '{task_id}' not found in {plan_rel}");
    };
    set_task_state(
        paths,
        plan_rel,
        &task.id,
        TaskStatus::Failed,
        Some(reason.to_string()),
    )
}

pub fn reset_tasks(paths: &WorkspacePaths, plan_rel: &str, task_id: Option<&str>) -> Result<usize> {
    let tasks = parse_plan_tasks(paths, plan_rel)?;
    let mut count = 0usize;
    match task_id {
        Some(id) => {
            let Some(task) = tasks.iter().find(|t| t.id.eq_ignore_ascii_case(id)) else {
                bail!("task '{id}' not found in {plan_rel}");
            };
            update_markdown_checkboxes(paths, plan_rel, &task.id, false)?;
            set_task_state(paths, plan_rel, &task.id, TaskStatus::Pending, None)?;
            count = 1;
        }
        None => {
            let mut state = load_state(paths, plan_rel).unwrap_or_default();
            state.tasks.clear();
            save_state(paths, &state)?;
            for task in &tasks {
                if update_markdown_checkboxes(paths, plan_rel, &task.id, false)? {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

fn state_file_path(paths: &WorkspacePaths) -> std::path::PathBuf {
    paths.dng_dir.join("plan_state.json")
}

fn load_state(paths: &WorkspacePaths, plan_rel: &str) -> Result<PlanStateFile> {
    let path = state_file_path(paths);
    if !path.exists() {
        return Ok(PlanStateFile {
            plan_path: plan_rel.to_string(),
            tasks: BTreeMap::new(),
        });
    }
    let raw = fs::read_to_string(&path)?;
    let mut parsed: PlanStateFile = serde_json::from_str(&raw)?;
    if parsed.plan_path.is_empty() {
        parsed.plan_path = plan_rel.to_string();
    }
    Ok(parsed)
}

fn save_state(paths: &WorkspacePaths, state: &PlanStateFile) -> Result<()> {
    fs::create_dir_all(&paths.dng_dir)?;
    let path = state_file_path(paths);
    let raw = serde_json::to_string_pretty(state)?;
    fs::write(path, raw)?;
    Ok(())
}

fn set_task_state(
    paths: &WorkspacePaths,
    plan_rel: &str,
    id: &str,
    status: TaskStatus,
    last_error: Option<String>,
) -> Result<()> {
    let mut state = load_state(paths, plan_rel).unwrap_or_else(|_| PlanStateFile {
        plan_path: plan_rel.to_string(),
        tasks: BTreeMap::new(),
    });
    state.plan_path = plan_rel.to_string();
    state.tasks.insert(
        id.to_string(),
        StoredTaskState {
            status,
            last_error,
            updated_at: Utc::now().to_rfc3339(),
        },
    );
    save_state(paths, &state)
}

pub fn update_markdown_checkboxes(
    paths: &WorkspacePaths,
    plan_rel: &str,
    task_id: &str,
    checked: bool,
) -> Result<bool> {
    let full = paths.resolve_safe_path(plan_rel, true)?;
    let raw = fs::read_to_string(&full)?;
    let (updated, changed) = rewrite_task_checkboxes_in_markdown(&raw, task_id, checked)?;
    if changed {
        fs::write(&full, updated)?;
    }
    Ok(changed)
}

fn rewrite_task_checkboxes_in_markdown(
    raw: &str,
    task_id: &str,
    checked: bool,
) -> Result<(String, bool)> {
    let task_re = Regex::new(r"^####\s+(T\d+):\s*(.+)$")?;
    let phase_re = Regex::new(r"^###\s+(.+)$")?;
    let line_ending = if raw.contains("\r\n") { "\r\n" } else { "\n" };

    let mut out_lines: Vec<String> = Vec::new();
    let mut in_target = false;
    let mut changed = false;

    for line in raw.lines() {
        let trimmed_end = line.trim_end_matches('\r');
        if let Some(cap) = task_re.captures(trimmed_end) {
            in_target = cap[1].eq_ignore_ascii_case(task_id);
        } else if in_target && (phase_re.is_match(trimmed_end) || trimmed_end.starts_with("---")) {
            in_target = false;
        }

        if in_target {
            if checked && trimmed_end.contains("- [ ] ") {
                out_lines.push(trimmed_end.replacen("- [ ] ", "- [x] ", 1));
                changed = true;
                continue;
            } else if !checked && (trimmed_end.contains("- [x] ") || trimmed_end.contains("- [X] "))
            {
                let replaced = trimmed_end
                    .replacen("- [x] ", "- [ ] ", 1)
                    .replacen("- [X] ", "- [ ] ", 1);
                out_lines.push(replaced);
                changed = true;
                continue;
            }
        }
        out_lines.push(trimmed_end.to_string());
    }

    let mut result = out_lines.join(line_ending);
    if raw.ends_with('\n') && !result.ends_with('\n') {
        result.push_str(line_ending);
    }
    Ok((result, changed))
}

fn run_cargo_check(root: &Path, program: &str, args: &[&str]) -> Result<CheckCommandResult> {
    let output = Command::new(program)
        .args(args)
        .current_dir(root)
        .output()
        .with_context(|| format!("execute {program} {}", args.join(" ")))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let mut warnings = 0usize;
    let mut errors = 0usize;
    let mut seen_diag = HashSet::new();
    let mut important = Vec::new();

    for line in combined.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let lower = t.to_ascii_lowercase();
        let is_summary_warn = lower.starts_with("warning: `") && lower.contains("generated");
        let is_summary_err = lower.starts_with("error: could not compile");
        if (lower.contains(": warning:") || lower.starts_with("warning:")) && !is_summary_warn {
            if seen_diag.insert(t.to_string()) {
                warnings += 1;
            }
            important.push(t.to_string());
        } else if (lower.contains(": error:") || lower.starts_with("error[") || lower.starts_with("error:"))
            && !is_summary_err
        {
            if seen_diag.insert(t.to_string()) {
                errors += 1;
            }
            important.push(t.to_string());
        } else if lower.starts_with("test result:") || lower.contains("failures:") {
            important.push(t.to_string());
        }
    }

    if important.is_empty() {
        important = combined
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(str::to_string)
            .collect();
    } else if important.len() > 40 {
        let len = important.len();
        important = important.into_iter().skip(len - 40).collect();
    }

    Ok(CheckCommandResult {
        command: format!("{program} {}", args.join(" ")),
        exit_code,
        warnings,
        errors,
        tail_lines: important,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PLAN: &str = r#"# Plan

### Giai đoạn 1 — Nền tảng

#### T01: Dọn sạch warning
- **Phạm vi**: `crates/app/src/.rs`, `crates/app/src/editor.rs`.
- **Việc cần làm**: Xóa file rác và thêm doc.
- **Yêu cầu bắt buộc**:
  - [ ] File rác bị xóa.
  - [ ] `cargo check -p dng-app` 0 warnings.

#### T02: Theme Liquid Glass
- **Phạm vi**: `crates/app/src/theme.rs`.
- **Việc cần làm**: Thêm token Liquid Glass.
- **Yêu cầu bắt buộc**:
  - [x] Có Dark và Light theme.
"#;

    #[test]
    fn test_parse_plan_markdown_extracts_tasks_and_status() {
        let state = PlanStateFile::default();
        let tasks = parse_plan_markdown(SAMPLE_PLAN, &state).unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].id, "T01");
        assert_eq!(tasks[0].status, TaskStatus::Pending);
        assert_eq!(tasks[0].requirements.len(), 2);
        assert_eq!(tasks[1].id, "T02");
        assert_eq!(tasks[1].status, TaskStatus::Done);
    }

    #[test]
    fn test_rewrite_checkboxes_toggles_only_target_task() {
        let (updated, changed) =
            rewrite_task_checkboxes_in_markdown(SAMPLE_PLAN, "T01", true).unwrap();
        assert!(changed);
        let state = PlanStateFile::default();
        let tasks = parse_plan_markdown(&updated, &state).unwrap();
        assert_eq!(tasks[0].status, TaskStatus::Done);
        assert!(tasks[0].requirements.iter().all(|r| r.checked));

        let (reset, reset_changed) =
            rewrite_task_checkboxes_in_markdown(&updated, "T01", false).unwrap();
        assert!(reset_changed);
        let tasks_after = parse_plan_markdown(&reset, &state).unwrap();
        assert_eq!(tasks_after[0].status, TaskStatus::Pending);
        assert_eq!(tasks_after[1].status, TaskStatus::Done);
    }
}
